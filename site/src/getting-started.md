---
title: Getting started
description: Install nest-ultrafast as a devDependency of a NestJS application, check it, build it into a single executable and run it; or build the CLI from a checkout.
---

# Getting started

nest-ultrafast is a devDependency of your NestJS application. Its CLI, `nest-ultrafast`, runs the TypeScript frontend with Node.js and lowers the result once to a program of its own. By default it attaches that program to a prebuilt **engine**, installed by npm for your machine, with no Rust compiler involved; `--native` prints it as Rust and builds it with cargo instead, from a checkout of the repository.

::: warning Not on npm yet
The npm packages are built, installed from a local registry into fresh applications and tested in CI, and `npm publish --dry-run` accepts them, but the first release waits for the project's npm account. Until then `npm i -D nest-ultrafast` finds nothing: build the CLI [from a checkout](#from-source), or install the packed tarballs as the [Docker example](https://github.com/junjuny0227/nest-ultrafast/blob/main/examples/docker/README.md#before-nest-ultrafast-is-on-npm) does.
:::

## Prerequisites

- **Node.js 22** or newer (the `engines` minimum).
- **macOS or Linux**, on arm64 or x64; on Linux, glibc or musl ([Platforms](./deployment#platforms)). Windows is not supported yet: use WSL2 or Docker.
- A NestJS application whose dependencies are installed: the frontend type-checks the program the way `nest build` does.
- No Rust. Only `--native` builds need a Rust toolchain, and a checkout.

## Installation

```bash
npm i -D nest-ultrafast
```

npm installs `nest-ultrafast` (a small launcher, the TypeScript frontend and the `typescript` 6.0.3 it is tested with) and one `@nest-ultrafast/<platform>` package, the one whose `os`, `cpu` and `libc` match the machine, with the CLI and the prebuilt engine. Then swap the two scripts of the Nest starter's `package.json`, `nest build` and `node dist/main`:

```json [package.json]
{
  "scripts": {
    "build": "nest-ultrafast build",
    "start:prod": "./dist/app"
  }
}
```

## Build an application

The repository contains small, unchanged Nest applications under `difftest/apps/`. The simplest one is `hello-world`:

```ts [difftest/apps/hello-world/src/app.controller.ts]
import { Controller, Get } from '@nestjs/common';

@Controller()
export class AppController {
  @Get()
  getHello(): string {
    return 'Hello World!';
  }

  @Get('info')
  getInfo() {
    return {
      name: 'nest-ultrafast',
      version: 1,
      ratio: 0.5,
      tags: ['rust', 'nest'],
      nested: { ok: true, nothing: null },
      10: 'integer keys come first in JavaScript',
    };
  }
}
```

In a copy of it, with nest-ultrafast installed from a local registry and no `cargo` or `rustc` on `PATH` (macOS arm64, 2026-12-14), `check` reports whether it can be built, and the build writes `dist/app`. No cargo runs: the build takes about as long as the TypeScript frontend.

```bash
$ npx nest-ultrafast check
nest-ultrafast: /path/to/app is supported (1 module, 3 controllers, 0 providers, 13 routes); `nest-ultrafast build` builds it
$ npm run build
nest-ultrafast: built /path/to/app/dist/app (engine /path/to/app/node_modules/@nest-ultrafast/darwin-arm64/bin/nest-ultrafast-engine, 8250 bytes of program)
```

`check` builds nothing and needs no engine; see [Check, targets and Docker](./deployment#check-without-building).

## Run the binary

The executable is self-contained: it needs neither Node.js nor `node_modules`. It reads its port the way the app does (`process.env.PORT ?? 3000`):

```bash
$ PORT=3000 npm run start:prod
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

$ curl http://localhost:3000/info
{"10":"integer keys come first in JavaScript","name":"nest-ultrafast","version":1,"ratio":0.5,"tags":["rust","nest"],"nested":{"ok":true,"nothing":null}}
```

The headers are Express's (`X-Powered-By`, the weak `ETag`, the content type `res.send` picks), and the JSON keeps JavaScript's property order: the integer-like key `10` comes first, as `JSON.stringify` puts it.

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

`nest-ultrafast check` takes only `--app`. The project is loaded the way `nest build` loads it: `tsconfig.build.json` (else `tsconfig.json`), plus `sourceRoot` and `entryFile` from `nest-cli.json` (defaults `src` and `main`).

An installed CLI finds the frontend in the `nest-ultrafast` package and the engine next to itself in `@nest-ultrafast/<platform>`; both must be the same version. A CLI built in a checkout finds `frontend/index.mjs`, the engine `target/release/nest-ultrafast-engine` and, for `--native`, `crates/nest-ultrafast-runtime` in that checkout. `NEST_ULTRAFAST_FRONTEND`, `NEST_ULTRAFAST_ENGINE` and `NEST_ULTRAFAST_RUNTIME` point elsewhere. A missing engine, an engine of another LIR version or a file that is not an engine fails the build with a message that says which and how to fix it; there is no silent fallback to cargo.

## The native build

`--native` builds the same application the way every build worked before M7: the lowered program is printed as Rust, written to `<app>/.nest-ultrafast/` (with its own `target/`) and compiled by cargo against the runtime crate. It needs a Rust toolchain and the runtime's sources, which the npm package does not ship: from an npm install, `--native` stops and says to build without it, or from a [checkout](#from-source).

```bash
./target/debug/nest-ultrafast build --native --app difftest/apps/hello-world
./target/debug/nest-ultrafast build --native --debug --app difftest/apps/hello-world   # without optimizations
```

The result is the same `<app>/dist/app`, run the same way, and answers the same: all ten difftest apps match real Nest in both modes. Both builds come from one lowering, so what the lowering cannot express fails either with [`NU0011`](./diagnostics#nu0011), and one never falls back to the other.

**When to use it.** On the [benchmark](./benchmarks), native binaries were smaller (1.35 to 1.60 MiB against 2.65 to 2.70 MiB), used about half the memory (3.0 to 3.3 MiB idle against 6.5 to 7.1 MiB) and were ready 1.6 to 3.0 ms sooner, and the engine served 0 to 14% fewer requests per second, the most on the route with the most application code per request. The price is a Rust toolchain and a cargo build per app: 7.7 to 9.3 s the first time, 0.9 to 1.6 s after a change, against about half a second for an engine build.

## From source

For contributors, for `--native`, and until the first release. Clone the repository, install the Node side (TypeScript 6.0.3 for the frontend, and NestJS for the test applications), and build the CLI and the engine; this needs **Rust 1.88** or newer (the `rust-version` of the workspace; CI checks it), once:

```bash
git clone https://github.com/junjuny0227/nest-ultrafast.git
cd nest-ultrafast
npm ci                                                    # TypeScript 6.0.3 for the frontend, NestJS for the difftest apps
cargo build --locked -p nest-ultrafast-cli                # ./target/debug/nest-ultrafast
cargo build --release --locked -p nest-ultrafast-engine   # ./target/release/nest-ultrafast-engine
```

```bash
$ ./target/debug/nest-ultrafast --version
nest-ultrafast 0.1.0
```

Building the engine compiles the runtime in release mode, once. Every application is then built by attaching its program to a copy of it:

```bash
$ ./target/debug/nest-ultrafast build --app difftest/apps/hello-world
nest-ultrafast: built /path/to/nest-ultrafast/difftest/apps/hello-world/dist/app (engine /path/to/nest-ultrafast/target/release/nest-ultrafast-engine, 8250 bytes of program)
$ PORT=3000 ./difftest/apps/hello-world/dist/app
nest-ultrafast: listening on port 3000
```

## When the build fails

An application that uses something nest-ultrafast cannot translate does not get a binary, in either mode. The build (and `check`, word for word) prints one rustc-style diagnostic per problem and exits with status 1. These are the first diagnostics of a real run on the test fixture `crates/nest-ultrafast-cli/tests/fixtures/unsupported`:

```txt
error[NU0006]: `app.enableCors();` is not supported yet
  --> src/main.ts:6:3
   = help: bootstrap supports `NestFactory.create(AppModule)`, `app.useGlobalPipes/Guards/Interceptors(new X())`, `app.setGlobalPrefix(prefix, { exclude })`, `app.enableShutdownHooks()`, `app.listen(port)` and, after it, statements such as `console.log(`...${await app.getUrl()}`)`
error[NU0007]: `static` fields are not supported yet
  --> src/cats.controller.ts:29:3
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
