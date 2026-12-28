---
title: Contributing
description: How to work on nest-ultrafast - the repository layout, the checks to run, and how to add difftest cases, apps, packages and documentation.
---

# Contributing

nest-ultrafast is developed on [GitHub](https://github.com/junjuny0227/nest-ultrafast) and licensed under **Apache-2.0**.

## Reporting a problem {#reporting-a-problem}

[New issue](https://github.com/junjuny0227/nest-ultrafast/issues/new/choose) offers two forms:

- **[Unsupported API or construct](https://github.com/junjuny0227/nest-ultrafast/issues/new?template=unsupported.yml)**: one `NU` diagnostic that stops the build of an application `nest build` builds. You rarely need to open it yourself: a failing `check` or `build` prints a link to it with the code, location, message, package, source line and versions filled in ([Reporting a diagnostic](./diagnostics#reporting-a-diagnostic)).
- **[Different from NestJS](https://github.com/junjuny0227/nest-ultrafast/issues/new?template=difference.yml)**: a built binary answers a request differently from the same application on Nest. This is the most serious kind of bug here, because nothing warns about it: the project's rule is to fail the build rather than approximate. Give the request, both responses, the build mode and a minimal application or a repository link.

Questions (how to use it, whether something is supported, what a diagnostic means) go to [Discussions](https://github.com/junjuny0227/nest-ultrafast/discussions/categories/q-a). Anything else, such as a crash of the CLI or the frontend, an install problem or a mistake in these docs, can be a blank issue.

## Repository layout

```txt
crates/nest-ultrafast-cli/        `nest-ultrafast` binary: runs the frontend and translator, attaches
                                  the program to the engine, or runs cargo (--native)
crates/nest-ultrafast-translate/  IR types, Nest semantics, the lowering to LIR (lower.rs),
                                  Rust code generation from LIR (codegen.rs, codegen/body.rs)
crates/nest-ultrafast-lir/        the lowered program both backends share: types, JSON codec
                                  with a version check, verify, the payload format
crates/nest-ultrafast-engine/     the prebuilt engine of the default build: the runtime plus a
                                  bytecode VM, and its side of the supported packages
crates/nest-ultrafast-runtime/    in the engine and linked by --native apps: JS values, promises, console,
                                  DI container, routing, body parsing, pipes, ValidationPipe,
                                  guards, interceptors, exceptions, serializer,
                                  Express res.send and middleware, CORS, Nest's Logger,
                                  fastify/ (Nest on Fastify), wire.rs and payload.rs (a
                                  connection's bytes and a request's body, as Node reads them),
                                  packages/ (one module per supported package), hyper
                                  server, shutdown signals
frontend/                         TypeScript frontend (Node, typescript 6.0.3) → JSON IR or diagnostics
difftest/run.mjs                  differential test runner (engine mode; --native for the cargo build)
difftest/lib.mjs                  oracle/candidate comparison, shared with the corpus runner
difftest/wiring.mjs               NU0009 diagnostics against Nest's startup errors
difftest/shutdown.mjs             enableShutdownHooks() hook order and exit against Nest
difftest/observe.mjs              @nestjs/observe's log lines against Nest
difftest/startup.mjs              what main.ts does at startup against Nest (stdout, Logger lines, exit status)
difftest/logs.mjs                 the application's Logger lines at startup and per request against Nest
difftest/schedule.mjs             the lines @nestjs/schedule's jobs write, both programs started at one instant
difftest/wire.mjs                 the bytes of raw connections against Nest (its rows are in wire-rows.mjs)
difftest/ws.mjs, io.mjs           WebSocket gateways on ws and on Socket.IO (rows in ws-rows.mjs and io-rows.mjs)
difftest/cases/<app>.json         requests per app (<app>.env.json: the process's variables)
difftest/apps/<app>/              unchanged NestJS apps
corpus/                           nestjs/nest sample apps: list, runner (run.mjs), results.json
corpus/real/                      real GitHub apps pinned by commit: apps.toml, run.mjs, analyze.mjs, results.json
bench/                            benchmark of Node, native and engine builds (run.mjs, results/)
compat/                           plan for porting nestjs/nest's own tests
npm/                              the npm packages: nest-ultrafast (launcher, platforms.json) and the
                                  @nest-ultrafast/<platform> template; launcher tests
scripts/npm/                      pack.mjs (assembles and packs the packages), registry.mjs (local registry)
scripts/release/                  the release's steps: stage, version, publish, e2e, docker-e2e
scripts/ci/                       nest-new.mjs: a fresh nest new app, checked, built and compared;
                                  drift.mjs: the newest versions inside the supported ranges, difftested
examples/docker/                  a Nest app as one binary on distroless
docs/                             architecture, diagnostics, difftest, benchmarks, releasing; design/js-interop-spike.md
spikes/js-interop/                the JS-interop spike's prototype (its own Cargo workspace, outside CI)
site/                             this documentation site (VitePress)
```

### Module map {#module-map}

What each part of the repository is, with a link to its main file:

| Path | What it is |
|---|---|
| [`crates/nest-ultrafast-cli`](https://github.com/junjuny0227/nest-ultrafast/blob/main/crates/nest-ultrafast-cli/src/main.rs) | The `nest-ultrafast` binary: runs the frontend, renders diagnostics, calls the translator, attaches the program to the engine and signs it (`engine.rs`), or with `--native` writes `<app>/.nest-ultrafast/` and runs `cargo build` (`build.rs`); `check` (`check.rs`), the `--target` platforms (`target.rs`), and where the frontend, engine and runtime are, installed or in a checkout (`paths.rs`) |
| [`crates/nest-ultrafast-translate`](https://github.com/junjuny0227/nest-ultrafast/blob/main/crates/nest-ultrafast-translate/src/lib.rs) | IR types (`ir.rs`), Nest semantics (`nest.rs`), DI wiring check (`wiring.rs`), lowering to LIR for both backends (`lower.rs`), the native backend's Rust printed from LIR (`codegen.rs`, bodies in `codegen/body.rs`), `packages/` |
| [`crates/nest-ultrafast-lir`](https://github.com/junjuny0227/nest-ultrafast/blob/main/crates/nest-ultrafast-lir/src/lib.rs) | The lowered program (LIR) both backends share: types, JSON codec with a version check, `verify`, and the payload format that attaches it to the engine (`payload.rs`, with Mach-O signature handling) |
| [`crates/nest-ultrafast-engine`](https://github.com/junjuny0227/nest-ultrafast/blob/main/crates/nest-ultrafast-engine/src/lib.rs) | The prebuilt engine of the default build: the runtime plus the bytecode VM (`vm.rs`), the assembly of the app from its LIR (`app.rs`) and the engine's side of the supported packages (`packages/`) |
| [`crates/nest-ultrafast-runtime`](https://github.com/junjuny0227/nest-ultrafast/blob/main/crates/nest-ultrafast-runtime/src/lib.rs) | What the engine contains and `--native` apps link: `js/` (values, promises, timers, `JSON`, `util.inspect`, RxJS `map`/`tap`), `realm.rs`, `di.rs`, `router.rs`, `body.rs`, `querystring.rs`, `express.rs`, `exception.rs`, `pipeline.rs`, `pipes.rs`, `validation.rs`, `serializer.rs`, `middleware.rs`, `cors.rs` (the `cors` middleware of `app.enableCors()`), `server.rs` (hyper), `io.rs` (the one tokio runtime, database I/O), `pg/` (a Postgres client that behaves like node-pg), `signal.rs`, `env.rs` (`process.env`), `log.rs` (Nest's `Logger` and its levels, since M15 also the application's own logger), `boot.rs` (M15: the application value, `NestFactory.create()` and `app.*` as operations), `settings.rs` (M15: Express's settings, `trust proxy` with proxy-addr), `packages/` (since M15 also cookie-parser); since 0.18.0 (M23) `fastify/` (Fastify's routing, body parsers, query, replies, listening, static files and views, beside Express's), `wire.rs` (between the socket and hyper: checks heads and body framing as Node's parser does, answers what Node refuses, ends the connection) and `payload.rs` (the only reader of a request's body: when a parser or multer asks, keeping no more than its limit) |
| [`frontend/`](https://github.com/junjuny0227/nest-ultrafast/blob/main/frontend/index.mjs) | TypeScript frontend (Node, typescript 6.0.3): `project.mjs` (loads like `nest build`, reads a TypeScript 5 app's tsconfig with TypeScript 5's rules), `symbols.mjs`, `collect.mjs`, `loadorder.mjs`, `handler.mjs`, `bootstrap.mjs`, `fastify.mjs` (M23: which application runs on Fastify, and what is refused there), `diagnostics.mjs`, `packages/` |
| [`difftest/`](https://github.com/junjuny0227/nest-ultrafast/blob/main/docs/difftest.md) | `run.mjs` (the differential test, engine mode by default, `--native` for the cargo build), `lib.mjs` (shared with the corpus), `wiring.mjs`, `shutdown.mjs`, `observe.mjs` (`@nestjs/observe`'s log lines), `startup.mjs` (what `main.ts` does at startup), `logs.mjs` (the application's `Logger` lines), `schedule.mjs` (the lines scheduled jobs write, since M17), `wire.mjs` (the bytes of raw connections, its rows in `wire-rows.mjs`, since M23), `apps/<app>/` (111 unchanged Nest apps, 100 with cases, since M23, 0.18.0; 91 and 84 at M22, 73 and 69 at M17, 66 and 65 at M16), `cases/<app>.json` and `cases/<app>.env.json` (the process's variables for an app) |
| [`corpus/`](https://github.com/junjuny0227/nest-ultrafast/blob/main/corpus/README.md) | The 39 nestjs/nest samples: `apps.toml`, `run.mjs` (`--mode engine`, `native` or `both`), `cases/`, generated `results.json` |
| [`corpus/real/`](https://github.com/junjuny0227/nest-ultrafast/blob/main/corpus/real/README.md) | The real-app corpus: 42 GitHub apps pinned by commit in `apps.toml` (fetched, since M15, into a cache outside the repository: `~/.cache/nest-ultrafast/corpus-real`, or `NEST_ULTRAFAST_REAL_CACHE`, `XDG_CACHE_HOME` or `run.mjs --cache <dir>`; `corpus/.cache/real` before), `run.mjs` (fetch, Nest 11 bump, install, `check --json`, the app's own `tsc` where the check stops at `NU0000`), `attribute.mjs`, `analyze.mjs` (the ranked blockers), `test.mjs`, generated `results.json` |
| [`bench/`](https://github.com/junjuny0227/nest-ultrafast/blob/main/bench/README.md) | The benchmark of Node, native and engine builds: `run.mjs`, `config.json`, `results/` |
| [`compat/`](https://github.com/junjuny0227/nest-ultrafast/blob/main/compat/README.md) | Plan for porting nestjs/nest's own tests; nothing ported yet |
| [`spikes/js-interop/`](https://github.com/junjuny0227/nest-ultrafast/blob/main/spikes/js-interop/README.md) | The JS-interop spike's prototype: QuickJS, Boa and V8 in a Rust host against Node, its own Cargo workspace, outside CI ([report](https://github.com/junjuny0227/nest-ultrafast/blob/main/docs/design/js-interop-spike.md)) |
| [`docs/`](https://github.com/junjuny0227/nest-ultrafast/blob/main/docs/architecture.md) | Architecture, diagnostics, difftest, benchmarks, releasing; `design/` (the JS-interop spike) |
| [`npm/`](https://github.com/junjuny0227/nest-ultrafast/blob/main/npm/nest-ultrafast/package.json) | The npm packages: `nest-ultrafast` (the launcher `bin/nest-ultrafast.mjs`, `lib/platform.mjs`, and `lib/platforms.json`, the one table of platforms) and the `@nest-ultrafast/<platform>` template; `test/launcher.test.mjs` |
| [`scripts/npm/`](https://github.com/junjuny0227/nest-ultrafast/blob/main/scripts/npm/pack.mjs) | `pack.mjs` assembles and packs the seven packages from `dist-bin/<platform>/`, checking every binary; `registry.mjs` runs a throwaway local registry (verdaccio) |
| [`scripts/release/`](https://github.com/junjuny0227/nest-ultrafast/blob/main/scripts/release/publish.mjs) | The release's steps: `stage.sh`, `version.mjs`, `publish.mjs` (a dry run unless in the release workflow), `e2e.sh` and `compare.mjs` (install, build without Rust, compare with real Nest), `docker-e2e.sh` |
| [`scripts/ci/`](https://github.com/junjuny0227/nest-ultrafast/blob/main/scripts/ci/nest-new.mjs) | `nest-new.mjs`: scaffolds a fresh `nest new` app, checks it, builds it in both modes and compares it with real Nest; `drift.mjs`: installs the newest version inside every supported range and runs check and the difftest in both modes |
| [`examples/docker/`](https://github.com/junjuny0227/nest-ultrafast/blob/main/examples/docker/README.md) | A Nest app as one binary on distroless: `Dockerfile` (build in the image) and `Dockerfile.target` (copy a `--target` build) |
| [`.github/workflows/`](https://github.com/junjuny0227/nest-ultrafast/blob/main/.github/workflows/ci.yml) | `ci.yml` (every push), `nest-new.yml` (a fresh `nest new` app on every push and pull request and daily), `drift.yml` (the newest in-range versions, daily), `release.yml` (build, pack, test and publish; [docs/releasing.md](https://github.com/junjuny0227/nest-ultrafast/blob/main/docs/releasing.md)), `pages.yml` (the documentation site) |

## Checks

CI runs these on every push to `main` and every pull request, except the ones marked daily or by hand:

```bash
cargo test --workspace                                      # unit + end-to-end tests (needs npm install)
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
npm run difftest                                            # = node difftest/run.mjs: all 101 apps with cases against real Nest, engine mode (builds the release engine first)
node difftest/run.mjs hello-world                           # one app
node difftest/wiring.mjs                                    # NU0009 against Nest's startup errors
node difftest/shutdown.mjs                                  # enableShutdownHooks() against Nest (Unix)
node difftest/observe.mjs                                   # @nestjs/observe's log lines against Nest's
node difftest/startup.mjs                                   # main.ts at startup: stdout, Logger lines, exit status, hosts
node difftest/logs.mjs                                      # the application's Logger lines against Nest's
node difftest/schedule.mjs                                  # the lines scheduled jobs write against Nest's (M17)
node difftest/wire.mjs                                      # raw connections against Nest's: heads, bodies, closing (M23)
node difftest/ws.mjs                                        # gateways on ws (M24)
node difftest/io.mjs                                        # gateways on Socket.IO (M24)
node difftest/run.mjs --native                              # the same eight with build --native
node difftest/wiring.mjs --native
node difftest/shutdown.mjs --native
node difftest/observe.mjs --native
node difftest/startup.mjs --native
node difftest/logs.mjs --native
node difftest/schedule.mjs --native
node difftest/wire.mjs --native
node difftest/ws.mjs --native
node difftest/io.mjs --native
node scripts/ci/nest-new.mjs --cli 12 --mode both           # a fresh nest new app, both modes (the nest new workflow)
node scripts/ci/drift.mjs                                   # daily, not per push: the newest in-range versions in a scratch copy, both modes (the drift workflow; network, ~4.5 min on an M5)
node --test npm/test/launcher.test.mjs                      # the npm launcher (= npm run npm:test)
npm run corpus                                              # = node corpus/run.mjs: by hand: all 39 samples in both modes (network on first run; rewrites corpus/results.json; CI rebuilds the matching apps)
node corpus/run.mjs --app 01-cats-app --mode engine         # by hand: one app, one mode (engine, native or both)
node --test corpus/real/test.mjs                            # the real-app corpus harness (no network; in CI too)
node --test difftest/jwt.test.mjs                           # the JWT comparison and its negative controls (9 tests; in CI too)
node corpus/real/run.mjs                                    # by hand: the 42 real GitHub apps (network, ~47 GB of disk; rewrites corpus/real/results.json)
node corpus/real/analyze.mjs --write                        # by hand: the blocker tables of corpus/real/README.md, from results.json
```

## Rules of the project

- **Fail the build rather than approximate.** A construct that cannot be translated exactly gets a located `NUxxxx` diagnostic, not a best effort.
- **Codes are never reused.** A new kind of problem gets the next unused number; a supported construct's code just stops firing.
- **Measure, do not estimate.** Results in the docs come from runs (`corpus/results.json`, the difftest output, `bench/results/`), and a status is only ever set by a run, never by hand.
- **One place per kind of knowledge.** Facts of the program in the frontend, Nest's semantics in the translator, behavior on the wire in the runtime. See [How it works](./how-it-works).

## Adding difftest cases

Append objects to `difftest/cases/<app>.json`. A case does not state the expected response; the oracle produces it on every run.

```json [difftest/cases/hello-world.json]
{ "name": "matching If-None-Match is 304", "method": "GET", "path": "/",
  "headers": { "If-None-Match": "W/\"c-Lve95gjOVATpfV8EL5X4nxwjKHE\"" } }
```

| Field | Required | Meaning |
| --- | --- | --- |
| `name` | yes | shown in the output |
| `method` | yes | HTTP method, sent as is |
| `path` | yes | raw request target, sent without re-encoding |
| `headers` | no | request headers (an array value sends the header twice) |
| `body` | no | request body string |
| `concurrent` | no | send n copies at once and compare them as a multiset |
| `stdout` | no | `true`: also compare what each server printed to stdout |
| `mask` | no | regular expressions replaced in both responses; only for values that differ on every run |

## Adding a difftest app

1. Create `difftest/apps/<app>/` as an ordinary Nest app (`package.json`, `tsconfig.json`, `tsconfig.build.json`, `nest-cli.json`, `src/main.ts`), pinning the `@nestjs/*` and `typescript` versions as `hello-world` does. Add nothing for nest-ultrafast: the point is that the app is unchanged.
2. Read the port from `PORT` (`app.listen(process.env.PORT ?? <n>)`, or `ConfigService`'s `get('PORT')`), because the runner assigns ports through it.
3. Run `npm install` at the root; the app becomes an npm workspace through the `difftest/apps/*` glob.
4. Add `difftest/cases/<app>.json`.
5. If the app needs variables in the process's environment (a deployment's, besides its env files), add `difftest/cases/<app>.env.json`, one object of strings, given to both servers ([Verification](./verification#variables-of-the-process)).

## Adding a package

See [Packages: adding a package](./packages#adding-a-package): one module in the frontend, one in the translator, one in the runtime, a difftest app and the package's row in the diagnostics reference.

## This site

The documentation site lives in `site/`, with its own `package.json` (it is not an npm workspace of the repository):

```bash
cd site
npm ci
npm run dev          # local preview with hot reload
npm run build        # static site in site/.vitepress/dist
npm run check-links  # every internal link and #anchor of the build
```

English pages are in `site/src/`, Korean translations in `site/src/ko/`. A pull request that changes a page should change its translation too. The site is deployed to GitHub Pages by `.github/workflows/pages.yml`.

## Releases

The maintainer cuts releases: pushing a `v<version>` tag runs `.github/workflows/release.yml`, which builds the CLI and the engine for all six platforms, packs the seven npm packages, installs and runs them on every platform, and only then publishes them and creates a GitHub Release. Run by hand with `dry_run`, the workflow does all of it except the publish, which it replaces with `npm publish --dry-run`. The one-time npm setup and every step are in [docs/releasing.md](https://github.com/junjuny0227/nest-ultrafast/blob/main/docs/releasing.md).
