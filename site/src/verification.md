---
title: Verification
description: How nest-ultrafast checks that a translated app answers like real NestJS - the differential test, the wiring and shutdown checks, the corpus of nestjs/nest samples, the real-app corpus, CI and the daily drift workflow.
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
| `nest-new` (the `nest new` scaffold, unchanged) | M9 | 18/18 |
| `observe` (`@nestjs/observe` without `instrument`) | M9 | 15/15 |
| `config` (two env files, every dotenv case found, factories, paths) | M9 | 76/76 |
| `config-override` (`override`, `skipProcessEnv`, `ConfigModule` by itself) | M9 | 10/10 |
| `config-ignore` (`ignoreEnvFile`) | M9 | 6/6 |
| **total** | | **656/656** |

Three more checks run against real Nest:

- `node difftest/wiring.mjs`: for each wiring fixture, real Nest refuses to start and `nest-ultrafast build` refuses to build, **with the same message**. 14/14 match.
- `node difftest/shutdown.mjs`: `app.enableShutdownHooks()` on `SIGTERM`, `SIGINT` and `SIGHUP`, comparing the hook lines each process prints and how it ended. 3/3 match.
- `node difftest/observe.mjs` (M9): the log lines `@nestjs/observe` adds, which `run.mjs` does not compare: its startup notice (`LOG`, and `WARN` with `NODE_ENV=production`) on the `nest-new` app, 35 lines of the `observe` app (the "produced no spans" errors, a 500's error, and the `   Trace ID:` each ends with, from `x-request-id` or a random UUIDv7, masked by first appearance), and three variables that must stop the binary at startup because they would connect Observe. Nest's `[Nest] <pid> - <date>` prefix and the binary's `nest-ultrafast: ` are stripped first. 6/6 match.

**Both build modes.** Each run checks one mode: [engine mode](./how-it-works#engine-mode), the default, or the native build with `--native`. Every app runs in both and matches in both (656/656 each); `node difftest/wiring.mjs`, `node difftest/shutdown.mjs` and `node difftest/observe.mjs` take the same flag and match 14/14, 3/3 and 6/6 in both modes. `--engine` is still accepted and changes nothing. An app that worked in one mode only would be listed, with the reason, in the `excluded` table of `difftest/run.mjs`, and a full run would say that it skipped it; the table is empty. Everything but the candidate build, the cases and the comparison included, is the same in both modes.

::: tip Negative controls
To check that the runner can actually fail, behavior in the runtime was temporarily broken and the difftest run again: route matching made case-sensitive, the `ParseIntPipe` message changed (params: 95/104), the lifecycle hook order reversed (di: 43/45), the interceptor chain nested in reverse (pipeline: 54/59), the cache key taken from `request.path` (cache-manager: 19/60), an env file winning over the process (config: 72/76), `get` not splitting property paths (config: 64/76), the runtime ignoring `x-request-id` (observe.mjs: 5/6), and more. Every change was reverted afterwards.
:::

`crates/nest-ultrafast-runtime/tests/js_semantics.rs` compares the runtime's JavaScript semantics (number formatting, `JSON.parse` errors, property order, `+`, query and body parsing, `console.log` formatting) with a real Node.js process on thousands of generated inputs.

## The corpus

The corpus measures progress against real-world code: the **39 sample apps** of the nestjs/nest repository (`sample/01-cats-app` to `sample/39-file-storage`), pinned to commit `41d2d064e13c48999ef71f60cbefd6e549b88012` and built unchanged.

```bash
npm run corpus                                       # node corpus/run.mjs: all 39 apps, both modes
node corpus/run.mjs --app 01-cats-app                # one app
node corpus/run.mjs --app 01-cats-app --mode native  # one mode: engine, native or both (the default)
```

For each app the runner installs the dependencies, builds it in engine mode (`nest-ultrafast build`) and then in native mode (`nest-ultrafast build --native`), and, if a build succeeded and `corpus/cases/<app>.json` exists, compares that build with real Nest using the difftest's code before the next one replaces it. The result is `corpus/results.json`, with one result per app and mode, deterministic so that a diff shows only real changes. The runner ends by saying whether the two modes' results differ anywhere.

**Current state: 8/39 build, 6 match, in both modes.** The two modes agree on every app, down to every located diagnostic of the 31 that do not build. The M9 rerun changed no status: `@nestjs/config` now translates in `39-file-storage`, which still needs `@nestjs/storage`, multer and more, and six apps report other diagnostics than before (for example `NestFactory.create()` options are now reported at the option). The `nest new` app is not a nestjs/nest sample; the difftest and the `nest new` workflow cover it.

| App | Status (engine and native) | Cases |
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

## The real-app corpus

The samples are small apps that each show one feature. The real-app corpus ([`corpus/real/`](https://github.com/junjuny0227/nest-ultrafast/blob/main/corpus/real/README.md), on `main`, not in 0.2.1) measures nest-ultrafast against **42 real NestJS applications** from GitHub, products and services people run, to find which packages and core features block the most real apps. Each is pinned by commit in `corpus/real/apps.toml` with its license (MIT 18, AGPL-3.0 14, Apache-2.0 7, GPL-3.0 1, NOASSERTION 2), its Nest major and the packages it uses, and fetched into the gitignored `corpus/.cache/real`; no source of theirs is committed here. The **20 Nest 12 apps** are measured as they are. The **22 Nest 11 apps** get only their `@nestjs/*` versions bumped to Nest 12 (no source or tsconfig change) and are marked `upgraded`.

```bash
node corpus/real/run.mjs              # every app (about an hour cold, 7.5 min with cached installs; ~47 GB of disk)
node corpus/real/run.mjs --app kan    # one app; the other results are kept
node corpus/real/analyze.mjs --write  # the blocker tables of corpus/real/README.md, from results.json
node --test corpus/real/test.mjs      # the harness's own tests, no network (also in CI)
```

For each app the runner fetches the pinned commit, applies the Nest 11 bump, installs with the app's package manager without lifecycle scripts, and runs [`nest-ultrafast check --json`](./diagnostics#machine-readable-output) in two passes: **as-is**, the drop-in number, and, only where as-is stopped at a TypeScript error, **ts6-config**, where the tsconfig gets the TypeScript 5 defaults the app relies on (sources untouched, the tsconfig restored afterwards). Where a pass is supported it builds in engine and native mode. Everything is written to `corpus/real/results.json`, with every diagnostic of every pass except TypeScript's own errors past the first 200 per pass, which are counted per TS code (the full list stays in the gitignored cache). Measured on 2026-12-14 on macOS arm64 (Apple M5, 32 GB, Node.js 26.13.0).

**Current state: 0 of 42 build, in either pass.** 41 were measured, and every one stops at `check` with located diagnostics from the frontend; none reached the wiring check or the lowering, so none was built or compared with real Nest. One app cannot be installed from its repository (`install_error`).

| Where the drop-in check (pass as-is) stops | Nest 12 apps | upgraded apps |
| --- | --- | --- |
| `NU0000`: TypeScript errors (2 of them: the tsconfig alone) | 4 | 20 |
| the entry file `main.ts` (modules not read) | 9 | 1 |
| `NU0008`: project layout | 2 | 1 |
| modules read, other diagnostics | 4 | 0 |
| install failed | 1 | 0 |

What the data says:

- **Not drop-in for apps on TypeScript 5.** nest-ultrafast type-checks with its own TypeScript 6.0.3. As they are, 24 apps stop at `NU0000`, 21 of them on TypeScript 5.9; on 13 of the 24 the app's own `tsc --noEmit` passes. Pass ts6-config, which only edits compiler options (`strict`, `esModuleInterop`, `types`, `rootDir`, `ignoreDeprecations`), gets 9 of the 24 past it. See the [known issues](./diagnostics#nu0000).
- **Packages dominate.** Each app imports a median of 22 packages at run time that nest-ultrafast does not reproduce (5 `@nestjs/*`, 16 other npm packages), 454 different ones in all (21 `@nestjs/*`, 23 third-party Nest integrations, 410 other npm packages). By apps blocked: `@nestjs/swagger` 32 of 41, `@nestjs/schedule` 24, `@nestjs/jwt` 22, `@nestjs/throttler` 18, `@nestjs/passport` 17; passport-jwt 17, zod 17, helmet 16, nestjs-pino 15.
- **One package at a time gets no app to build soon.** Fixing every known blocker in the order of apps blocked, no app reaches zero known blockers before the 76th fix. If application code could call any npm package, the same order gets 1 app to zero after 11 fixes, 3 after 14 and 6 after 20.
- **The bootstrap is the first core blocker.** Statements next to `bootstrap()` in the entry file (13 apps), `bootstrap()` called in another form such as `.catch()` (11), the listen port from configuration (11), other code in `bootstrap()` (9), `app.use()` middleware (8), `app.get(ConfigService)` or `app.get(Logger)` (8).
- **Nest 11 apps after the bump** all install, 13 of the 22 with a fallback (`--legacy-peer-deps` or the engines check off; 2 of the 20 Nest 12 apps needed one). 20 have a dependency whose peer range excludes the installed Nest or TypeScript, and 9 fail their own `tsc` after the bump, an upper bound, since the corpus does not measure them before it. Beyond that they hit the same blockers as the Nest 12 apps.

Known blockers are a **lower bound**: a TypeScript error or a `main.ts` the frontend cannot read stops it before the rest, so the harness also counts the packages each app imports at run time from its source. The [roadmap](./roadmap#next) shows what was decided from these numbers. Every table, app by app, is in [corpus/real/README.md](https://github.com/junjuny0227/nest-ultrafast/blob/main/corpus/real/README.md).

The corpus has no differential cases: only 3 of the 42 apps start without a database or Redis, and an app whose real Nest dies without its database cannot match. CI runs only the harness's tests; the corpus itself needs the network and about 47 GB of disk, more than a GitHub runner has, and is run by hand.

## CI

`.github/workflows/ci.yml` runs on every push to `main` and every pull request, on `ubuntu-latest` with Node.js 22, in six jobs:

1. **tests, rustfmt, clippy, native-mode difftest**: `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked`, `node --test corpus/real/test.mjs` (the [real-app corpus](#the-real-app-corpus) harness's tests, no network), then `node difftest/run.mjs --native`, `node difftest/wiring.mjs --native`, `node difftest/shutdown.mjs --native` and `node difftest/observe.mjs --native`;
2. **difftest (engine mode, the default)**: it builds the release engine, checks that the engine run without a program exits 1 with its "without an application" message, then runs `node difftest/run.mjs`, `node difftest/wiring.mjs`, `node difftest/shutdown.mjs` and `node difftest/observe.mjs`;
3. **corpus parity (matching apps, engine and native mode)**: every app committed as `matches` in `corpus/results.json`, per mode, is rebuilt in both modes from a fresh `results.json`, and the job fails unless each one is `matches` with every case matched in every mode it was committed as matching in;
4. **rust-version (1.88)**: `cargo check --workspace --all-targets --locked` on Rust 1.88, the workspace's `rust-version`;
5. **npm install, build and serve without Rust**, on Linux (`linux-x64-gnu`) and on macOS (`darwin-arm64`): the launcher's tests, then the CLI and the engine are built, packed into the npm packages, published to a throwaway local registry and installed into a fresh copy of `hello-world` with `npm i -D nest-ultrafast`; the app is built with no `cargo` or `rustc` on `PATH`, and every one of its difftest cases is compared with real NestJS;
6. **examples/docker (linux-x64-musl)**: the [Docker example](./deployment#docker) built from the packed `linux-x64-musl` package, and the image must give real NestJS's answers to `GET /` and `GET /nope`.

`.github/workflows/nest-new.yml` (M9) checks the app a NestJS developer gets today, on every push to `main`, every pull request and daily, on Node.js 24 (the npm 10 of Node.js 22 failed to install the scaffold on CI): `scripts/ci/nest-new.mjs` scaffolds a fresh app with `npx @nestjs/cli@12 new` (the newest 12.x, nothing pinned), fails if the scaffold no longer wires `@nestjs/observe`, requires `nest-ultrafast check` to pass, builds the app in engine and native mode, and compares each binary with the app on real NestJS: every case of `difftest/cases/nest-new.json`, and Observe's startup notice. A release of `@nestjs/cli` or `@nestjs/observe` that changes the default app fails it even without a push here.

The release workflow (`.github/workflows/release.yml`) runs the same install-and-run checks on all six platforms before anything is published.

The full corpus is run by hand and its results are committed; CI runs the matching apps as a guard. Performance is measured separately, by hand, by the [benchmark](./benchmarks); the "spawn to first TCP accept" time the difftest prints for both servers is a single sample from a correctness run, not a measurement.

### The drift workflow

[`.github/workflows/drift.yml`](https://github.com/junjuny0227/nest-ultrafast/blob/main/.github/workflows/drift.yml) (since the [tested-range version policy](./packages#version-policy)) runs daily at 04:47 UTC, by hand, and on every push to `main` that changes a range or the workflow. It watches the versions the build accepts but the committed lockfile does not install: [`scripts/ci/drift.mjs`](https://github.com/junjuny0227/nest-ultrafast/blob/main/scripts/ci/drift.mjs) reads every range from the frontend's registries (Nest core, `ValidationPipe`'s packages and each supported package with what it runs, so a new package or range is picked up without touching the script), makes each one an npm `override`, and installs the newest version inside it with no lockfile. It prints, per range, the tested floor, the lockfile's version and the installed one (`tested`, `newer than tested` or `OUT OF RANGE`), also in the job summary, and then runs on that install:

1. `nest-ultrafast check` on every difftest app: any `NU0010` fails it;
2. per build mode, engine and native: `difftest/run.mjs`, `wiring.mjs`, `shutdown.mjs` and `observe.mjs`;
3. `cargo test -p nest-ultrafast-runtime --test serve_static --test config`, which compare the runtime's ports of npm code (send's helpers, the mime-types table, dotenv's parser, es-toolkit's `toPath`) with the installed packages.

Any difference with real Nest, or any step that fails, turns it red, the day the release is published and with no push here. The exact pins (`mime-types`, `mime-db`) get no override: a new `mime-db` fails the check step instead. Locally, `node scripts/ci/drift.mjs` does the same in a scratch copy of the checkout (`--mode engine` for one mode, `--pin name@version` to measure one version, such as a new floor). On macOS arm64 (Apple M5, Node.js 24.21.0, 2026-12-14) it took about 4.5 minutes and installed `@nestjs/*` 12.6.3 (floor 12.6.2), `dotenv` 18.0.10 (floor 18.0.3) and `es-toolkit` 1.54.0 (floor 1.53.1), everything else at its floor; `check` reported no diagnostic, and the difftest matched 656/656 in each mode, with wiring 14/14, shutdown 3/3 and observe 6/6 in both. Pinned to `keyv` 6.2.0, above its range, it failed: one app refused and 11 `NU0010`.
