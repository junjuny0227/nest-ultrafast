---
title: Introduction
description: nest-ultrafast builds an unchanged NestJS application as a native Rust executable that answers HTTP requests the way the Node.js app does.
---

# Introduction

nest-ultrafast reads the [TypeScript](https://www.typescriptlang.org) sources of a [NestJS](https://nestjs.com) application and builds a native [Rust](https://www.rust-lang.org) executable that answers HTTP requests the way the same application does on [Node.js](https://nodejs.org). Nothing in the application changes: you run `nest-ultrafast build` in place of `nest build`. By default the build attaches the application's lowered program to a prebuilt engine and needs no Rust compiler; `--native` compiles it with cargo instead.

The idea comes from [spring-ultrafast](https://github.com/rlaope/spring-ultrafast), which does the same for [Spring Boot](https://spring.io/projects/spring-boot).

## Philosophy

A translated application is only useful if it behaves like the original. nest-ultrafast therefore takes one rule further than a compiler usually does: **if it cannot translate something exactly, the build fails.** It names the construct with an `NUxxxx` code and a `file:line:column`, and it never falls back to a partial or approximate binary.

```txt
error[NU0003]: `@Next` is not supported yet
  --> src/cats.controller.ts:20:9
```

"Behaves like the original" is not a claim made by reading the code. It is measured: the [differential test](./verification) builds each test application twice, once as the real Node.js app and once with nest-ultrafast, sends both the same requests, and compares status, headers and body byte for byte.

::: tip
Everything observable on the wire is reproduced in the runtime: [Express](https://expressjs.com) 5 routing, Nest's body parsers, `res.send`, exception bodies, ETags, JavaScript's number formatting and object key order. See [How it works](./how-it-works).
:::

## Status

nest-ultrafast is **pre-alpha**. The milestones so far:

| Milestone | Scope | State |
| --- | --- | --- |
| M0 | Controllers in a root module, `@Get`/`@Post`/`@Put`/`@Patch`/`@Delete`, `NestFactory.create()` + `app.listen()` | <span class="nu-yes">done</span> |
| M1 | Request input (`@Param`, `@Query`, `@Body`, `@Headers`, parse pipes, `@HttpCode`, `@Header`) and handler logic | <span class="nu-yes">done</span> |
| M2 | Dependency injection: providers, constructor injection, module imports and exports | <span class="nu-yes">done</span> |
| M3 | `async` code and `console.log` (M3a); pipes, `ValidationPipe`, guards and interceptors (M3b) | <span class="nu-yes">done</span> |
| M4 | Custom providers, `@Inject` tokens, dynamic modules; bootstrap quick wins and the serializer | <span class="nu-yes">done</span> |
| M5 | [Official packages](./packages), one module each: `@nestjs/serve-static`, `@nestjs/cache-manager`, `@nestjs/event-emitter`; later packages came with M10 and M11 ([roadmap](./roadmap#done)) | <span class="nu-yes">done</span> |
| M6 | [Engine mode](./how-it-works#engine-mode), then opt-in as `build --engine`: a prebuilt engine runs the app's lowered program, no Rust toolchain; the native build prints Rust from the same lowering | <span class="nu-yes">done</span> |
| M7 | Engine mode is the default build, the cargo build stays as `--native`; difftest and corpus checked in both modes; a [benchmark](./benchmarks) of Node, native and engine | <span class="nu-yes">done</span> |
| M8 | [Distribution through npm](./deployment): a devDependency with prebuilt CLI and engine packages for six platforms, `nest-ultrafast check`, `build --target`, a release workflow, a Docker example; 0.1.0 published 2026-12-14 | <span class="nu-yes">done</span> |
| M9 | Real applications. First part done, released in 0.2.0: the default `nest new` app with [`@nestjs/observe`](./packages#nestjs-observe), `NestFactory.create()` options, [`@nestjs/config`](./packages#nestjs-config) and `process.env`; released in 0.2.1, [tested version ranges](./packages#version-policy) for every package and Nest core with a daily drift check; released in 0.3.0: a [real-app corpus](./verification#the-real-app-corpus) of 42 GitHub apps (none builds yet), `check --json`, TypeScript 5 tsconfigs, the tsconfig and entry file chosen the way `nest build` does, the [`main.ts` forms](./diagnostics#nu0006) real apps use, the corpus measured again, and a measured [JavaScript-interop spike](./roadmap#this-round); making real apps build continues in M10 and M11 | <span class="nu-yes">done</span> |
| M10 | The core blockers of the 7 real apps that reach their modules: route parameters (custom decorators, `ParseUUIDPipe`), `Logger` fields of providers, everyday syntax (`?.`, destructuring, loops, `switch`), module-level constants, enums and functions, constructor bodies, getters, statics and inheritance, `try`/`catch`, `@Req()`/`@Res()`; and the decorators of [`@nestjs/swagger`](./packages#nestjs-swagger). Released in 0.4.0 ([roadmap](./roadmap#m10)) | <span class="nu-yes">done</span> |
| M11 | Authentication: [`@nestjs/jwt`](./packages#nestjs-jwt) with HMAC secrets, [`@nestjs/passport`](./packages#nestjs-passport) with passport-jwt and passport-local strategies and the guards that extend `AuthGuard`, factories that call methods of injected class instances, caught errors read and printed exactly or refused, and the `@nestjs/swagger` arguments M10 rejected that only read literal values. Released in 0.5.0 ([roadmap](./roadmap#m11)) | <span class="nu-yes">done</span> |
| M12 | The JavaScript standard library, exactly like Node 26 or refused: string, number and `Math` methods, `Date`, `Map`/`Set` and their iteration, array methods with callbacks (V8's sort), `Object.*`, `JSON`, and Node's `crypto` hashes, `Buffer`, `node:path`, `URL` ([what is supported](./compatibility#standard-library)). Released in 0.6.0 ([roadmap](./roadmap#m12)) | <span class="nu-yes">done</span> |
| M13 | Postgres through [`@nestjs/typeorm`](./packages#nestjs-typeorm), exactly like Nest on Node (responses, every statement sent, the tables' contents) or refused: the postgres driver, `DataSource.query()`, entities, repositories with their find and write methods, query builders, migrations at startup, on a Postgres client in the binary that behaves like node-pg ([what is supported](./compatibility#typeorm)). Released in 0.7.0 ([roadmap](./roadmap#m13)) | <span class="nu-yes">done</span> |
| M14 | Prisma 7.10.1 on Postgres, exactly like Nest on Node or refused: an application class that extends `PrismaClient` with `@prisma/adapter-pg`, model reads with relations and aggregates, writes, raw SQL, `PrismaClientKnownRequestError` and interactive transactions, each query compiled by Prisma's own query compiler linked into the binary (Rust 1.89 to build it; [what is supported](./compatibility#prisma)). Released in 0.8.0 ([roadmap](./roadmap#m14)) | <span class="nu-yes">done</span> |
| M15 | The bootstrap in `main.ts` as application code, exactly like Nest on Node or refused: `app` a value that helpers take and return, branches, `try`, `createApp()`, the listen callback, CORS computed at startup; Express settings, body parsers, `rawBody`, static files; the application's own LoggerService; `app.use()` middleware, [helmet](./packages#helmet) and [cookie-parser](./packages#cookie-parser) ([what is supported](./compatibility#bootstrap)). On `main`, not released yet ([roadmap](./roadmap#m15)) | <span class="nu-yes">done on main</span> |

Of the 39 [sample applications](https://github.com/nestjs/nest/tree/master/sample) in the nestjs/nest repository, **8 build unchanged** and **6 answer like real Nest** on every case of their corpus tests (`01-cats-app`, `20-cache`, `21-serializer`, `24-serve-static`, `25-dynamic-modules`, `30-event-emitter`), in engine mode and with `--native` alike. CI checks every one of those six in both modes on every push. The other 31 stop with the same located diagnostics in both modes; none crashes. M9 changed no corpus status: the one sample that uses `@nestjs/config` still needs `@nestjs/storage`, and the `nest new` app is not a sample. The [differential test](./verification)'s 54 apps, the default `nest new` app among them, match real Nest on 4383/4383 cases in both modes (at `920252b`, M15 on `main`; the six TypeORM and four Prisma apps also on every statement sent to Postgres and the tables' contents), with 68/68 startup scenarios of `main.ts` (since 0.3.0) and 10/10 runs of the application's `Logger` lines (since M10), and a CI workflow scaffolds a fresh `nest new` app on every push and daily. See [Verification](./verification#the-corpus).

**Real applications do not build yet: 0 of 42.** The [real-app corpus](./verification#the-real-app-corpus) pins 42 NestJS apps from GitHub by commit, 20 on Nest 12 measured as they are and 22 on Nest 11 measured with only their dependency versions bumped to Nest 12 (marked `upgraded`). 41 were measured, and all of them stop at `check` with located diagnostics; one cannot be installed from its repository. Measured again at `1012db9`, after this round's fixes: TypeScript errors are no longer the wall (24 apps stopped there before, 13 now, and 12 of those fail their own `tsc` too), no app stops at the project layout (3 before), 21 stop at `main.ts` and 7 get past it into their modules (0 before). M10 then worked on those 7: measured again at `544d7df`, their diagnostics went from 1,992 to 1,095. M11 (0.5.0, measured at `db01ad0`) took them to 1,042, M12 (0.6.0, measured at `74bf5e1`) to 905, M13 (0.7.0, measured at `4119e9d`) to 836, and M14 (0.8.0, measured at `57473f4`) to 762, canvhq's Prisma 7 sites cleared. M15 (on `main`, measured at `920252b`) worked on `main.ts` itself: 21 of the 41 apps now get past it into their modules (7 before), so their module diagnostics are counted for the first time (1,211 to 11,300 in the 40 apps besides twenty), and the bootstrap's own diagnostics went from 322 to 296, Swagger setup (M16) first among them; none passes the check yet. Behind that, packages dominate, a median of 20 per app that nest-ultrafast does not reproduce. The corpus and `check --json` are new in 0.3.0.

Binaries were about 2.8 MB in engine mode and 1.4 to 1.7 MB with `--native` on macOS arm64 (the ten difftest apps there were before M9, on an Apple M5, 2026-12-14); since M14 the engine carries Prisma's query compiler, 12,093,904 bytes at `9bd2716` against 4,771,552 in 0.7.0, and an engine-mode binary is the engine plus the app's program. On the [benchmark](./benchmarks) (four apps, one shared Apple M5, Node.js v24.21.0), both builds were ready in 6 to 9 ms against 160 to 194 ms for Nest on Node, idled at 3 to 7 MiB against 99 to 107 MiB, and served 0.84 to 1.55 times Node's requests per second; on the app with the most guards and interceptors per request they were no faster than Node.

## Where to go next

<div class="nu-cards">
  <a class="nu-card" href="./getting-started.html"><strong>Getting started</strong><span>Install nest-ultrafast as a devDependency, check and build a Nest app, run the binary.</span></a>
  <a class="nu-card" href="./overview/controllers.html"><strong>Overview</strong><span>Controllers, providers, modules, pipes, guards, interceptors: what translates and what fails the build.</span></a>
  <a class="nu-card" href="./how-it-works.html"><strong>How it works</strong><span>Frontend, JSON IR, translator and runtime, and why the layers are split that way.</span></a>
  <a class="nu-card" href="./diagnostics.html"><strong>Diagnostics</strong><span>Every <code>NUxxxx</code> code, with real compiler output.</span></a>
</div>
