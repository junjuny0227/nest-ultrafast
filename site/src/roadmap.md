---
title: Roadmap
description: The nest-ultrafast milestones - what is done, what is in progress, and what comes next.
---

# Roadmap

nest-ultrafast grows milestone by milestone. A milestone is done when its features build, match real Nest in the [difftest](./verification), and everything outside them fails the build with a located diagnostic.

## Done

1. **M0**, the application shape: controllers in a root module, the route decorators, `NestFactory.create(AppModule)` plus `app.listen(port)`.
2. **M1**, request input and handler logic: `@Param`, `@Query`, `@Body`, `@Headers`, parse pipes, `@HttpCode`, `@Header`, and handler bodies in a defined JavaScript subset.
3. **M2**, dependency injection: providers, constructor injection, module imports and exports, lifecycle hooks, and wiring errors as build errors (`NU0009`).
4. **M3**, async handlers and services and `console.log` (M3a); pipes, `ValidationPipe`, guards and interceptors (M3b).
5. **Parity with nestjs/nest's `sample/01-cats-app`**: 20/20 corpus cases.
6. **M4**, custom providers, `@Inject` tokens and dynamic modules of the application.
7. **Bootstrap quick wins**: `setGlobalPrefix`, `enableShutdownHooks`, `module.hot`, `ClassSerializerInterceptor` and `randomUUID()` (corpus 5/39 build, 3 match).
8. **M6**, [engine mode](./how-it-works#engine-mode), then opt-in as `build --engine`: a prebuilt engine (the runtime plus a bytecode VM) with the app's lowered program (LIR) attached, no Rust toolchain needed. All ten difftest apps match in engine mode (531/531), with the 14 wiring errors and the 3 shutdown signals, and the native backend prints its Rust from the same lowering (new diagnostic [`NU0011`](./diagnostics#nu0011)).
9. **M7**, engine mode is the default build: `nest-ultrafast build` needs no Rust toolchain, the cargo build stays as `--native`, and `--engine` is accepted as a deprecated alias. The difftest (531/531), the wiring (14/14) and shutdown (3/3) checks and the corpus (8/39 build, 6 match) run in both modes, in CI too, and a [benchmark](./benchmarks) compares Node, native and engine on the same apps.
10. **M8**, [distribution through npm](./deployment) as a devDependency: the `nest-ultrafast` package with a launcher and the frontend, prebuilt CLI and engine packages for six platforms (macOS and Linux, glibc and musl), [`nest-ultrafast check`](./deployment#check-without-building), [`build --target`](./deployment#build-for-another-platform), a release workflow that builds, packs, installs and tests every platform before it publishes, and a [Docker example](./deployment#docker). 0.1.0 was published on npm on 2026-12-14. Windows is not in M8: use WSL2 or Docker.

## In progress

11. **M5**, official packages, one module each. The package layer, `@nestjs/serve-static`, `@nestjs/cache-manager` and `@nestjs/event-emitter` are done (corpus 8/39 build, 6 match). Not yet: `forRootAsync()`/`registerAsync()`, `renderPath`, `setHeaders`, `transformIndexHtml`, regular expressions in `exclude`, cache stores, wildcard or async listeners, and every other package.
12. **M9**, real applications. The first part is done and released in 0.2.0:
    - the default app of `nest new` builds unchanged and matches real Nest in both modes, with [`@nestjs/observe`](./packages#nestjs-observe) reproduced unconnected (it never sends telemetry; what would connect it fails at build or at startup) and `NestFactory.create()` options read one by one ([`NU0006`](./diagnostics#nu0006));
    - [`@nestjs/config`](./packages#nestjs-config) (difftested on 12.1.1) with real `.env` files and `process.env` semantics, and `process.env.NAME` in translated code;
    - the difftest grew to 15 apps, 656/656 in both modes, `difftest/observe.mjs` compares Observe's log lines (6/6), and a CI workflow scaffolds a fresh app with the newest `@nestjs/cli` 12.x on every push and daily.

    The corpus stayed at 8/39 build, 6 match: the one sample that uses `@nestjs/config` (`39-file-storage`) still needs `@nestjs/storage` and more, and the `nest new` app is not a sample. Next in M9: what the corpus data says unblocks the most, and the `@nestjs/config` options real apps use next (`expandVariables`, injecting a namespace by `KEY`).

    Released in 0.2.1: a [tested-range version policy](./packages#version-policy). Every supported package, the packages it runs and Nest core accept their tested version up to the next major (0.x: the next minor) instead of one exact version, Nest core as `>=12.6.2 <13.0.0` ([compatibility](./compatibility#what-the-behavior-is-compared-against)), and a [daily drift workflow](./verification#the-drift-workflow) difftests the newest versions inside the ranges in both modes.

    On `main` since 0.2.1: the [real-app corpus](./verification#the-real-app-corpus), 42 NestJS apps from GitHub pinned by commit, and `nest-ultrafast check --json` for it. **None of the 42 builds yet**; its ranked blockers decided what comes next.

## Next

The owner decided the next steps on 2026-12-14, from the real-app corpus:

13. **Cheap fixes first, then measure the real-app corpus again.** Compatibility with tsconfigs written for TypeScript 5 (24 apps stop at `NU0000` as they are; on 13 of them the app's own `tsc` passes), the `main.ts`/bootstrap forms real apps use (the top core blockers: statements next to `bootstrap()` in 13 apps, `bootstrap()` called in another form in 11, the listen port from configuration in 11), and the `TS5069` bug (`declarationMap` kept under `composite: false`, 2 apps). They come first because the known blockers are a lower bound: a TypeScript error or a `main.ts` the frontend cannot read hides everything behind it, and these fixes are cheap, so the next measurement shows what they uncover.
14. **In parallel, a JavaScript-interop spike**: a JavaScript engine in the binary that runs real npm packages' code. The data points there: adding support package by package, in the order of apps blocked, gets no app to zero known blockers before the 76th fix, while with arbitrary npm calls allowed 1 app reaches zero after 11 fixes and 6 after 20. The spike is an experiment, not a promise; its result decides whether interop becomes the following milestone.
15. **Not next: package-by-package support** (Swagger first). `@nestjs/swagger` blocks the most apps (32 of 41), but supporting it alone moves no app to a build.

Later: **exception filters** and the remaining core bootstrap calls (`NestFactory.create()` options other than Nest's defaults, such as `cors: true` and `logger`, server-sent events, standalone application contexts); growing the **corpus** of nestjs/nest sample apps that build and pass, and the **compat ledger** of nestjs/nest's own tests.

## The compatibility ledger

The difftest checks apps written for it. The ledger will check nest-ultrafast against **nestjs/nest's own test suite** (`packages/*/test` and `integration/*`), at the same pinned commit as the corpus. Nothing has been ported yet, and no tests have been counted, so it gives no totals. The plan:

1. **Inventory**: list the test files and cases at the pinned commit, with real counts.
2. **Classify** each case as in scope (behavior a translated app shows over HTTP) or out of scope (Node-only internals), each with a written reason.
3. **Port** in-scope cases: integration tests become difftest apps and cases; unit tests become Rust tests that cite the original file and test name.
4. **Ledger**: one file per package or suite, each entry with its status (`not_ported`, `ported_pass`, `ported_fail`, `out_of_scope`), and a summary computed from those files, never written by hand.

Tests for a feature are ported when the feature is built, so the ledger shows what is missing as well as what is done.
