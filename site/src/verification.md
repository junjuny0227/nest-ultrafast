---
title: Verification
description: How nest-ultrafast checks that a translated app answers like real NestJS - the differential test, the wiring and shutdown checks, the corpus of nestjs/nest samples, and CI.
---

# Verification

"Matches real NestJS" has one definition here: the **differential test**. It builds an unchanged Nest app twice, once as the real Node.js application (the **oracle**) and once with `nest-ultrafast build` (the **candidate**), sends both the same requests and compares the responses.

```bash
npm run difftest                    # every app that has a cases file
node difftest/run.mjs hello-world   # one app
```

## What the difftest does

For each app in `difftest/apps/` with a `difftest/cases/<app>.json`:

1. **Oracle build** with the app's own `tsc -p tsconfig.build.json`, writing `dist/main.js`.
2. **Candidate build** with `cargo run -q -p nest-ultrafast-cli -- build --app difftest/apps/<app>` (release), writing `dist/app`.
3. **Start both** on free ports with `PORT=<port>` and `NO_COLOR=1`.
4. **Send** each case to both with `node:http`, each request on a new connection. A case with `"concurrent": n` is sent n times at once and the n responses are compared as a multiset.
5. **Compare** status, headers and body, and print `ok` or `FAIL` with every difference.

A case does not state the expected response: the oracle produces it on every run.

### Normalization

Only these normalizations are applied:

- header names are lower-cased and header order is ignored; a repeated header is joined with `", "`;
- `date`, `connection` and `keep-alive` are dropped on both sides;
- status codes must be equal, header values must be equal as strings (`x-powered-by`, `content-type`, `content-length` and `etag` included), and bodies must be equal **byte for byte**;
- with `"stdout": true`, what each server printed to stdout while the case ran must be equal too.

A case whose response holds a value that differs on every run (the UUID of `randomUUID()`) may carry a `mask` of regular expressions, replaced in both responses before they are compared. Everything the mask does not replace is still compared exactly.

## Current result

Against NestJS 12.6.3 / `@nestjs/platform-express` on Express 5.3.0 / Node 26:

| App | Milestone | Cases matched |
| --- | --- | --- |
| `hello-world` | M0 | 28/28 |
| `params` | M1 | 104/104 |
| `di` | M2 | 45/45 |
| `async` | M3a | 46/46 |
| `pipeline` | M3b | 59/59 |
| `providers` | M4 | 43/43 |
| `bootstrap` | quick wins | 56/56 |
| `serve-static` | M5 | 60/60 |
| `cache-manager` | M5 | 60/60 |
| `event-emitter` | M5 | 30/30 (stdout compared) |

Two more checks run against real Nest:

- `node difftest/wiring.mjs`: for each wiring fixture, real Nest refuses to start and `nest-ultrafast build` refuses to build, **with the same message**. 14/14 match.
- `node difftest/shutdown.mjs`: `app.enableShutdownHooks()` on `SIGTERM`, `SIGINT` and `SIGHUP`, comparing the hook lines each process prints and how it ended. 3/3 match.

**Engine mode.** `node difftest/run.mjs --engine` runs the same cases against the [engine-mode](./how-it-works#engine-mode) build of the apps listed in `difftest/engine.json`, which since M6 is all ten: 531/531 match. `node difftest/wiring.mjs --engine` and `node difftest/shutdown.mjs --engine` match 14/14 and 3/3. The runner builds the release engine first; everything else, the cases and the comparison included, is the same.

::: tip Negative controls
To check that the runner can actually fail, behavior in the runtime was temporarily broken and the difftest run again: route matching made case-sensitive, the `ParseIntPipe` message changed (params: 95/104), the lifecycle hook order reversed (di: 43/45), the interceptor chain nested in reverse (pipeline: 54/59), the cache key taken from `request.path` (cache-manager: 19/60), and more. Every change was reverted afterwards.
:::

`crates/nest-ultrafast-runtime/tests/js_semantics.rs` compares the runtime's JavaScript semantics (number formatting, `JSON.parse` errors, property order, `+`, query and body parsing, `console.log` formatting) with a real Node.js process on thousands of generated inputs.

## The corpus

The corpus measures progress against real-world code: the **39 sample apps** of the nestjs/nest repository (`sample/01-cats-app` to `sample/39-file-storage`), pinned to commit `41d2d064e13c48999ef71f60cbefd6e549b88012` and built unchanged.

```bash
npm run corpus                          # node corpus/run.mjs: all 39 apps
node corpus/run.mjs --app 01-cats-app   # one app
```

For each app the runner installs the dependencies, builds with `nest-ultrafast build`, and, if the build succeeded and `corpus/cases/<app>.json` exists, compares it with real Nest using the difftest's code. The result is `corpus/results.json`, deterministic so that a diff shows only real changes.

**Current state: 8/39 build, 6 match.**

| App | Status | Cases |
| --- | --- | --- |
| `01-cats-app` | matches | 20/20 |
| `20-cache` | matches | 15/15 |
| `21-serializer` | matches | 12/12 |
| `24-serve-static` | matches | 23/23 |
| `25-dynamic-modules` | matches | 15/15 (random ids masked) |
| `30-event-emitter` | matches | 17/17 (stdout compared) |
| `08-webpack`, `34-hmr-esm` | builds | none: the real apps exit right after listening (`module.hot` in an ES module), so there is nothing to compare |

The other **31 apps stop with located diagnostics** (`unsupported`); none installs or builds wrongly. 28 of them need the runtime of a package (TypeORM, Mongoose, Sequelize, GraphQL, microservices, websockets, Fastify, Swagger, `@nestjs/jwt`, Bull, `@nestjs/schedule`, multer, ...), and 3 need larger core features: a Babel build (`09-babel-example`), a standalone application context (`18-context`) and server-sent events (`28-sse`).

| Status | Meaning |
| --- | --- |
| `unsupported` | the build stops with located `NUxxxx` diagnostics: the correct failure mode for missing features |
| `build_error` | the build fails any other way: a bug |
| `builds` | the build succeeds; there is no cases file, so nothing was compared |
| `mismatch` | builds, but a case differs from real Nest |
| `matches` | builds, and every case matches real Nest |

## CI

`.github/workflows/ci.yml` runs on every push to `main` and every pull request, on `ubuntu-latest` with Node.js 22:

1. `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked`;
2. `node difftest/run.mjs`, `node difftest/wiring.mjs`, `node difftest/shutdown.mjs`;
3. an **engine-mode** job: it builds the release engine, checks that the engine run without a program exits 1 with its "without an application" message, then runs `node difftest/run.mjs --engine`, `node difftest/wiring.mjs --engine` and `node difftest/shutdown.mjs --engine`;
4. the **corpus parity guard**: every app committed as `matches` in `corpus/results.json` is rebuilt from a fresh `results.json` and the job fails unless each one is `matches` with every case matched;
5. `cargo check --workspace --all-targets --locked` on Rust 1.88, the workspace's `rust-version`.

The full corpus is run by hand and its results are committed; CI runs the matching apps as a guard. No benchmarks have been run: the difftest prints a "spawn to first TCP accept" time for both servers, but that is a single sample from a correctness run, not a benchmark.
