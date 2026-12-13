---
title: Getting started
description: Build the nest-ultrafast CLI and engine from a checkout, translate a NestJS application into a single executable and run it.
---

# Getting started

nest-ultrafast is used from a source checkout of the repository. The CLI, `nest-ultrafast`, runs the TypeScript frontend with Node.js and lowers the result once to a program of its own. By default it attaches that program to a prebuilt **engine**, with no Rust compiler involved; `--native` prints it as Rust and builds it with cargo instead.

## Prerequisites

- **Node.js 22** or newer (the `engines` minimum).
- A NestJS application whose dependencies are installed: the frontend type-checks the program the way `nest build` does.
- **Rust 1.88** or newer (the `rust-version` of the workspace; CI checks it), to build the CLI and the engine from the checkout once. Building an application needs no Rust; only `--native` builds do. Prebuilt engines through npm are planned for M8 ([Roadmap](./roadmap)).

## Installation

Clone the repository, install the Node side (TypeScript 6.0.3 for the frontend, and NestJS for the test applications), and build the CLI and the engine:

```bash
git clone https://github.com/junjuny0227/nest-ultrafast.git
cd nest-ultrafast
npm ci                                                    # TypeScript 6.0.3 for the frontend, NestJS for the difftest apps
cargo build --locked -p nest-ultrafast-cli                # ./target/debug/nest-ultrafast
cargo build --release --locked -p nest-ultrafast-engine   # ./target/release/nest-ultrafast-engine
```

```bash
$ ./target/debug/nest-ultrafast --version
nest-ultrafast 0.0.1
```

Building the engine compiles the runtime in release mode, once. Every application is then built by attaching its program to a copy of it.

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

Translate and build it. No cargo runs: the build takes about as long as the TypeScript frontend and writes `<app>/dist/app`:

```bash
$ ./target/debug/nest-ultrafast build --app difftest/apps/hello-world
nest-ultrafast: built /path/to/nest-ultrafast/difftest/apps/hello-world/dist/app (engine /path/to/nest-ultrafast/target/release/nest-ultrafast-engine, 8250 bytes of program)
```

## Run the binary

The executable is self-contained. It reads its port the way the app does (`process.env.PORT ?? 3000`):

```bash
$ PORT=3000 ./difftest/apps/hello-world/dist/app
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

## The native build

`--native` builds the same application the way every build worked before M7: the lowered program is printed as Rust, written to `<app>/.nest-ultrafast/` (with its own `target/`) and compiled by cargo against the runtime crate. It needs a Rust toolchain.

```bash
./target/debug/nest-ultrafast build --native --app difftest/apps/hello-world
./target/debug/nest-ultrafast build --native --debug --app difftest/apps/hello-world   # without optimizations
```

The result is the same `<app>/dist/app`, run the same way, and answers the same: all ten difftest apps match real Nest in both modes. Both builds come from one lowering, so what the lowering cannot express fails either with [`NU0011`](./diagnostics#nu0011), and one never falls back to the other.

**When to use it.** On the [benchmark](./benchmarks), native binaries were smaller (1.35 to 1.60 MiB against 2.65 to 2.70 MiB), used about half the memory (3.0 to 3.3 MiB idle against 6.5 to 7.1 MiB) and were ready 1.6 to 3.0 ms sooner, and the engine served 0 to 14% fewer requests per second, the most on the route with the most application code per request. The price is a Rust toolchain and a cargo build per app: 7.7 to 9.3 s the first time, 0.9 to 1.6 s after a change, against about half a second for an engine build.

## Your own application

Point `--app` at the directory that holds the application's `tsconfig.json`:

```bash
./target/debug/nest-ultrafast build --app path/to/your-app
./target/debug/nest-ultrafast build --emit --app path/to/your-app            # IR + LIR, no build
./target/debug/nest-ultrafast build --native --app path/to/your-app          # cargo build of generated Rust
./target/debug/nest-ultrafast build --native --emit --app path/to/your-app   # IR + generated Rust, no build
```

| Option | Meaning |
| --- | --- |
| `--app <APP>` | Application root, the directory with `tsconfig.json` (default `.`) |
| `--out <OUT>` | Where to put the executable (default `<app>/dist/app`) |
| `--emit` | Print the IR and the lowered program (LIR), build nothing; with `--native`, the IR and the generated Rust |
| `--native` | Generate Rust and compile it with cargo instead of attaching the program to the prebuilt engine (needs a Rust toolchain) |
| `--debug` | With `--native`: build the generated crate without `--release` (compiles faster) |
| `--engine` | Deprecated: engine mode is the default. Accepted so existing scripts keep working; cannot be combined with `--native` or `--debug` |

The project is loaded the way `nest build` loads it: `tsconfig.build.json` (else `tsconfig.json`), plus `sourceRoot` and `entryFile` from `nest-cli.json` (defaults `src` and `main`).

The CLI finds `frontend/index.mjs`, the engine `target/release/nest-ultrafast-engine` and, for `--native`, `crates/nest-ultrafast-runtime` relative to its own source checkout. Set `NEST_ULTRAFAST_FRONTEND`, `NEST_ULTRAFAST_ENGINE` or `NEST_ULTRAFAST_RUNTIME` to point elsewhere. A missing engine, an engine of another LIR version or a file that is not an engine fails the build with a message that says which and how to fix it (build the engine, set `NEST_ULTRAFAST_ENGINE`, or build with `--native`); there is no silent fallback to cargo.

## When the build fails

An application that uses something nest-ultrafast cannot translate does not get a binary, in either mode. The build prints one rustc-style diagnostic per problem and exits with status 1. These are the first diagnostics of a real run on the test fixture `crates/nest-ultrafast-cli/tests/fixtures/unsupported`:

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
