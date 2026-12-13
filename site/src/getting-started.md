---
title: Getting started
description: Build the nest-ultrafast CLI from a checkout, translate a NestJS application into a native executable and run it.
---

# Getting started

nest-ultrafast is used from a source checkout of the repository. The CLI, `nest-ultrafast`, runs the TypeScript frontend with Node.js and lowers the result once; the default build prints that as Rust and builds it with cargo, and `--engine` attaches it to a prebuilt engine without cargo.

## Prerequisites

- **Rust 1.88** or newer (the `rust-version` of the workspace; CI checks it).
- **Node.js 22** or newer (the `engines` minimum).
- A NestJS application whose dependencies are installed: the frontend type-checks the program the way `nest build` does.

## Installation

Clone the repository, install the Node side (TypeScript 6.0.3 for the frontend, and NestJS for the test applications), and build the CLI:

```bash
git clone https://github.com/junjuny0227/nest-ultrafast.git
cd nest-ultrafast
npm install                      # TypeScript 6.0.3 for the frontend, NestJS for the difftest apps
cargo build -p nest-ultrafast-cli     # builds ./target/debug/nest-ultrafast
```

```bash
$ ./target/debug/nest-ultrafast --version
nest-ultrafast 0.0.1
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

Translate and build it. This is a release build and writes `<app>/dist/app`:

```bash
$ ./target/debug/nest-ultrafast build --app difftest/apps/hello-world
nest-ultrafast: built /path/to/nest-ultrafast/difftest/apps/hello-world/dist/app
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
`--emit` prints the IR and the generated Rust instead of building (with `--engine`, the IR and the LIR), so you can see what each stage produced. `--debug` builds the generated crate without `--release`, which compiles faster.
:::

## Engine mode

`--engine` (M6, opt-in) builds the same application without a Rust compiler: the app's lowered program (LIR) is attached to a copy of a prebuilt engine, the runtime plus a bytecode VM, and the build takes about as long as the TypeScript frontend. Build the engine once from the checkout, then:

```bash
cargo build --release -p nest-ultrafast-engine     # target/release/nest-ultrafast-engine
./target/debug/nest-ultrafast build --engine --app difftest/apps/hello-world
```

The result is the same `<app>/dist/app`, run the same way, and answers the same as the native build: all ten difftest apps match real Nest in both modes. `NEST_ULTRAFAST_ENGINE` points the CLI at another engine. A missing engine, an engine of another LIR version or a file that is not an engine fails the build with a message that says which; there is no silent fallback to cargo. See [How it works](./how-it-works#engine-mode).

::: info
Engine mode is opt-in in M6. M7 makes it the default build and keeps today's cargo build as `--native`.
:::

## Your own application

Point `--app` at the directory that holds the application's `tsconfig.json`:

```bash
./target/debug/nest-ultrafast build --app path/to/your-app
./target/debug/nest-ultrafast build --emit --app path/to/your-app     # IR + generated Rust, no build
./target/debug/nest-ultrafast build --debug --app path/to/your-app    # without optimizations
./target/debug/nest-ultrafast build --engine --app path/to/your-app   # engine mode, no cargo
```

| Option | Meaning |
| --- | --- |
| `--app <APP>` | Application root, the directory with `tsconfig.json` (default `.`) |
| `--out <OUT>` | Where to put the executable (default `<app>/dist/app`) |
| `--emit` | Print the IR and the generated Rust (the LIR with `--engine`), build nothing |
| `--debug` | Build the generated crate without `--release` |
| `--engine` | Engine mode (M6, opt-in): attach the app's lowered program to the prebuilt engine instead of compiling Rust |

The project is loaded the way `nest build` loads it: `tsconfig.build.json` (else `tsconfig.json`), plus `sourceRoot` and `entryFile` from `nest-cli.json` (defaults `src` and `main`). The generated Cargo project goes in `<app>/.nest-ultrafast/`, with its own `target/`.

The CLI finds `frontend/index.mjs` and `crates/nest-ultrafast-runtime` relative to its own source checkout. Set `NEST_ULTRAFAST_FRONTEND` or `NEST_ULTRAFAST_RUNTIME` to point elsewhere.

## When the build fails

An application that uses something nest-ultrafast cannot translate does not get a binary. The build prints one rustc-style diagnostic per problem and exits with status 1. These are the first diagnostics of a real run on the test fixture `crates/nest-ultrafast-cli/tests/fixtures/unsupported`:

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
