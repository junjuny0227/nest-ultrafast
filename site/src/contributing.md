---
title: Contributing
description: How to work on nest-ultrafast - the repository layout, the checks to run, and how to add difftest cases, apps, packages and documentation.
---

# Contributing

nest-ultrafast is developed on [GitHub](https://github.com/junjuny0227/nest-ultrafast) and licensed under **Apache-2.0**.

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

## Checks

CI runs every one of these on every push to `main` and every pull request:

```bash
cargo test --workspace                                      # unit + end-to-end tests (needs npm install)
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
npm run difftest                                            # = node difftest/run.mjs, engine mode (builds the release engine first)
node difftest/run.mjs hello-world                           # one app
node difftest/wiring.mjs                                    # NU0009 against Nest's startup errors
node difftest/shutdown.mjs                                  # enableShutdownHooks() against Nest (Unix)
node difftest/observe.mjs                                   # @nestjs/observe's log lines against Nest's
node difftest/startup.mjs                                   # main.ts at startup: stdout, Logger lines, exit status, hosts
node difftest/logs.mjs                                      # the application's Logger lines against Nest's
node difftest/run.mjs --native                              # the same six with build --native
node difftest/wiring.mjs --native
node difftest/shutdown.mjs --native
node difftest/observe.mjs --native
node difftest/startup.mjs --native
node difftest/logs.mjs --native
node scripts/ci/nest-new.mjs --cli 12 --mode both           # a fresh nest new app, both modes (the nest new workflow)
node scripts/ci/drift.mjs                                   # daily, not per push: the newest in-range versions, both modes (the drift workflow)
node --test npm/test/launcher.test.mjs                      # the npm launcher (= npm run npm:test)
npm run corpus                                              # = node corpus/run.mjs, both modes (network on first run)
node --test corpus/real/test.mjs                            # the real-app corpus harness (no network; in CI too)
node corpus/real/run.mjs                                    # the 42 real GitHub apps (network, ~47 GB of disk)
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
