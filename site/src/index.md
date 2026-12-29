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
| M15 | The bootstrap in `main.ts` as application code, exactly like Nest on Node or refused: `app` a value that helpers take and return, branches, `try`, `createApp()`, the listen callback, CORS computed at startup; Express settings, body parsers, `rawBody`, static files; the application's own LoggerService; `app.use()` middleware, [helmet](./packages#helmet) and [cookie-parser](./packages#cookie-parser) ([what is supported](./compatibility#bootstrap)). Released in 0.9.0 ([roadmap](./roadmap#m15)) | <span class="nu-yes">done</span> |
| M16 | e-invoice-eu's Nest layer, exactly like Nest on Node or refused: Nest core from 12.5.0 and `@nestjs/swagger` from 12.1.2 with the forms that differ before a fix refused and a daily drift job at those floors, Nest's ExceptionsZone for a start that fails, `SwaggerModule.setup()` computed at build time and served byte for byte, file uploads through [multer](./packages#multer), and e-invoice-eu's config, logger and request forms; its library stays a located refusal. Released in 0.10.0 ([roadmap](./roadmap#m16)) | <span class="nu-yes">done</span> |
| M16b | `FileTypeValidator` reading the file's bytes, exactly like Nest on Node: a Rust port of file-type 22.3.0 with its ZIP reader, accepted at exactly that version, so the official sample `29-file-upload` builds unchanged. Released in 0.11.0 ([roadmap](./roadmap#m16b)) | <span class="nu-yes">done</span> |
| M17 | [`@nestjs/schedule`](./packages#nestjs-schedule) and [`@nestjs/throttler`](./packages#nestjs-throttler), exactly like Nest on Node or refused: `@Cron()` with time zones and DST (cron 4.4.0 and luxon ported, the IANA database of Node's ICU bundled), `@Interval()`, `@Timeout()`, `SchedulerRegistry` on the declared jobs, job errors and shutdown; `ThrottlerGuard` global, per route and extended, named throttlers, `@Throttle()`/`@SkipThrottle()` and the 429 with its headers; floors schedule 12.0.0 and throttler 6.6.0, so the official sample `27-scheduling` builds unchanged. Released in 0.12.0 ([roadmap](./roadmap#m17)) | <span class="nu-yes">done</span> |
| M18 | Nest core from 12.0.0, the whole 12.x major below the tested release, exactly like Nest on Node or refused: each release's differences answered as the installed release answers them (404s under the global prefix, exception bodies, `ParseUUIDPipe`, `Logger`, `ValidationPipe`, Express 5.2.1's responses, hook order), file uploads below 12.5.0 refused naming both releases, and the daily drift job's floor at 12.0.1 (12.0.0's JavaScript). Released in 0.13.0 ([roadmap](./roadmap#m18)) | <span class="nu-yes">done</span> |
| M17b | Jobs made at run time and Node's timers, exactly like Nest and cron on Node or refused: the application's own `cron` (`new CronJob()`, `CronJob.from()`, `new CronTime()`) with `SchedulerRegistry.addCronJob()`, `addInterval()` and `addTimeout()`, the luxon `DateTime`s cron returns, cron 4.4.0, 4.4.1 and 4.4.2 with their DST differences, `@Cron()` arguments read from the environment; `setTimeout()`/`setInterval()` with closures, `Timeout` values and exit status 1 when a callback's error escapes. Released in 0.14.0 ([roadmap](./roadmap#m17b)) | <span class="nu-yes">done</span> |
| Load-time code | The code Node runs when a file loads that the binary does not run, refused with located diagnostics instead of skipped: dotenv and its relatives outside `ConfigModule.forRoot()` ([`NU0006`](./diagnostics#nu0006)), top-level statements of files other than the entry file, module values and static fields and blocks computed only for their effect, and the application's decorators with an effect or whose result replaces the target ([`NU0004`](./diagnostics#nu0004)), by a default-deny check. Released in 0.15.0 ([roadmap](./roadmap#load-time-code)) | <span class="nu-yes">done</span> |
| M19 | Standalone application contexts, exactly like Nest on Node or refused: `NestFactory.createApplicationContext()` with no HTTP server, `get()` (also `{ strict: true }`), `select()` of a module or of a dynamic module's `const`, `resolve()`, `init()`, `close()` with the lifecycle hooks, `useLogger()`/`flushLogs()`, Nest's errors for tokens and modules that are not there, so the official sample `18-context` matches unchanged. Released in 0.16.0 ([roadmap](./roadmap#m19)) | <span class="nu-yes">done</span> |
| M20 | Server-sent events, exactly like Nest on Node or refused: `@Sse()` routes returning an Observable of RxJS `interval`, `timer`, `of`, `from` or `EMPTY` through `map`, `filter`, `take` and `tap`, Nest's event stream byte for byte (headers, ids, framing, errors, completion, a client that leaves) at every 12.x release; `forceCloseConnections: true`, `fs.readFileSync()` and the module's own path (`__dirname`, `fileURLToPath(import.meta.url)`), so the official sample `28-sse` matches unchanged. Released in 0.16.0 ([roadmap](./roadmap#m20)) | <span class="nu-yes">done</span> |
| M21 | Standard-schema validation, exactly like Nest on Node or refused: `StandardSchemaValidationPipe` and `StandardSchemaSerializerInterceptor` with a part of [zod and valibot](./packages#zod-and-valibot), their schemas read at build time, so the official samples `35-zod-validation` and `36-valibot-serializer` build unchanged. Released in 0.17.0 ([roadmap](./roadmap#m21)) | <span class="nu-yes">done</span> |
| M22 | Views on Express, exactly like Nest on Node or refused: `app.setViewEngine('hbs')`, `app.setBaseViewsDir()` and `@Render()` with a closed subset of Handlebars ([hbs](./packages#hbs)), so the official sample `15-mvc` builds unchanged. Released in 0.17.0 ([roadmap](./roadmap#m22)) | <span class="nu-yes">done</span> |
| M23 | Nest on the Fastify adapter, exactly like Nest on Node or refused: `new FastifyAdapter()` with routing, body parsers, static files and Handlebars views ([packages](./packages#nestjs-platform-fastify)), so the official samples `10-fastify` and `17-mvc-fastify` build unchanged; the HTTP server's connections and bodies as Node handles them, on both adapters. Released in 0.18.0 ([roadmap](./roadmap#m23)) | <span class="nu-yes">done</span> |
| M24 | [WebSocket gateways](./compatibility#gateways) on Express, exactly like Nest on Node or refused: on Socket.IO, Nest's default, and on ws, from Nest 12.5.0 on, so the official samples `02-gateways` and `16-gateways-ws` build unchanged. On `main`, not released ([roadmap](./roadmap#m24)) | <span class="nu-yes">done</span> |

Of the 39 [sample applications](https://github.com/nestjs/nest/tree/41d2d064e13c48999ef71f60cbefd6e549b88012/sample) in the nestjs/nest repository, **21 pass `check`** on `main` (M24, measured at `976d5ea`), and 19 with 0.18.0. In the sample corpus, **21 build unchanged** and **7 answer like real Nest** on every case of their corpus tests (`01-cats-app`, `18-context`, `20-cache`, `21-serializer`, `24-serve-static`, `25-dynamic-modules`, `30-event-emitter`), in engine mode and with `--native` alike (`corpus/results.json`); CI checks those seven in both modes on every push. `10-fastify`, `11-swagger`, `15-mvc`, `17-mvc-fastify`, `19-auth-jwt`, `28-sse`, `29-file-upload`, `35-zod-validation` and `36-valibot-serializer` match as difftest apps, their sources unchanged but the port, `02-gateways` and `16-gateways-ws` in the [gateway checks](./verification#gateways), and `27-scheduling`, which has no routes, by the lines its jobs write (`difftest/schedule.mjs`). The other 18 stop with located diagnostics; none crashes. The [differential test](./verification)'s 103 apps, the default `nest new` app and those seven samples among them, match real Nest on 6625/6625 cases in both modes (at `1c5f27a`, M24, on `main`; the seven TypeORM and five Prisma apps also on every statement sent to Postgres and the tables' contents), with 116/116 startup scenarios of `main.ts`, 15/15 runs of the application's `Logger` lines, 9/9 scheduler scenarios and 1,229 rows over [raw connections](./verification#raw-connections), and a CI workflow scaffolds a fresh `nest new` app on every push and daily. See [Verification](./verification#the-corpus).

**Real applications do not build yet: 0 of 42.** The [real-app corpus](./verification#the-real-app-corpus) pins 42 NestJS apps from GitHub by commit, 20 on Nest 12 measured as they are and 22 on Nest 11 measured with only their dependency versions bumped to Nest 12 (marked `upgraded`). 40 were measured at the latest run (`795de70`, M23), and all of them stop at `check` with located diagnostics; two cannot be installed (one from its repository, and ghostfolio since `@nestjs/*` 12.7.x). Measured again at `1012db9`, after this round's fixes: TypeScript errors are no longer the wall (24 apps stopped there before, 13 now, and 12 of those fail their own `tsc` too), no app stops at the project layout (3 before), 21 stop at `main.ts` and 7 get past it into their modules (0 before). M10 then worked on those 7: measured again at `544d7df`, their diagnostics went from 1,992 to 1,095. M11 (0.5.0, measured at `db01ad0`) took them to 1,042, M12 (0.6.0, measured at `74bf5e1`) to 905, M13 (0.7.0, measured at `4119e9d`) to 836, and M14 (0.8.0, measured at `57473f4`) to 762, canvhq's Prisma 7 sites cleared. M15 (0.9.0, measured at `920252b`) worked on `main.ts` itself: 21 of the 41 apps now get past it into their modules (7 before), so their module diagnostics are counted for the first time (1,211 to 11,300 in the 40 apps besides twenty), and the bootstrap's own diagnostics went from 322 to 296, Swagger setup first among them. M16 (0.10.0, measured at `a68bfa5`) took the 40 apps from 11,300 to 11,205 diagnostics and the bootstrap's from 296 to 262, with Swagger setup gone in 6 apps; still 21 reach their modules, and e-invoice-eu went from 32 to 12, every one a located refusal of its library, none in its Nest layer. M17 (measured at `8edcd0e`) took the 42 apps from 11,405 to 11,285 diagnostics: 138 of the 155 schedule and throttler sites cleared, the rest precise refusals (`@Throttle()` values read from the environment, `cron` imported, `@InjectThrottlerStorage()`); still 21 reach their modules. M18 (measured at `3f9733b`) took them from 11,285 to 11,282: the four version refusals of apps on Nest 12.0 to 12.4 are gone, and none of those apps builds yet for other reasons. M17b (on `main`, measured at `ffb3f35`) took them from 11,282 to 11,237: every timer-global site the scope report counted is cleared or refused precisely, and fire-and-forget promises surfaced behind many of them. Refusing dotenv outside `ConfigModule.forRoot()` (on `main`, measured at `cd85c83`) adds 12 located refusals in 7 apps: 11,233, with the 16 diagnostics of ghostfolio and hoppscotch out. Refusing the top-level code of files other than the entry file (on `main`, measured at `22a6fca`), which the binary silently skipped before, adds 88 located refusals in 14 apps, and a fixed misreport of `return { list }` lets mdm-api's methods compile further (18 more, net): 11,339. Refusing the static field initializers and `static { }` blocks the binary does not run (on `main`, measured at `cd47d1d`) adds 1, a static block in uhq-panel-os: 11,340. Refusing built-in calls that change a value they did not make and the application's decorators and class definitions with an effect (on `main`, measured at `193ec39`) adds 104 in 3 apps, 81 of them kan's method-wrapping decorator: 11,444. Making that check default-deny (on `main`, measured at `31fb6a2`) adds 34 in 3 apps: 11,478 (closing the leaks its third verification found, at `51807df`, changed none). M23 (0.18.0, measured at `795de70`) takes them from 11,471 to 18,611: the modules of two apps on Fastify, bookorbit and report-daily, are read for the first time, and 24 apps now reach their modules. None passes the check yet. Behind that, packages dominate, a median of 17 per app that nest-ultrafast does not reproduce. The corpus and `check --json` are new in 0.3.0.

Binaries were about 2.8 MB in engine mode and 1.4 to 1.7 MB with `--native` on macOS arm64 (the ten difftest apps there were before M9, on an Apple M5, 2026-12-14); since M14 the engine carries Prisma's query compiler, 12,093,904 bytes at `9bd2716` against 4,771,552 in 0.7.0, and an engine-mode binary is the engine plus the app's program; M16b's file-type port added 66,736 bytes to it (12,989,408 at `6102550`), and M17's scheduler with the time zone database 569,072 (13,558,512 at `8edcd0e`, against 12,989,440 at `fa56d18`), M18's older Nest releases 67,600 (13,626,096 at `40bf871`, against 13,558,496 for 0.12.0), and M17b's run-time jobs and timers 84,640 (13,710,736 at `8d365b7`; clean release builds, Apple M5). Since M16 an app that calls `SwaggerModule.setup()` carries swagger-ui-dist's files in one zstd frame: `hello-world` with one `setup()` built to 14,343,920 bytes instead of 12,587,680 in engine mode and 3,973,088 instead of 1,917,344 with `--native` (at `8b6ce48`). On the [benchmark](./benchmarks) (three apps on PostgreSQL through Prisma and TypeORM, at `374c06a`, Apple M5, Node.js v26.13.0), the default build was ready 18 to 19 ms after spawn against 233 to 247 ms for Nest on Node, idled at 23 to 28 MiB against 107 to 133 MiB, and served 0.85 to 1.54 times Node's requests per second, bounded by the database. The [earlier run without a database](./benchmarks#history-the-2026-12-13-run-without-a-database) (2026-12-13, four apps, one shared Apple M5, Node.js v24.21.0) had both builds ready in 6 to 9 ms against 160 to 194 ms for Nest on Node, idle at 3 to 7 MiB against 99 to 107 MiB, and serving 0.84 to 1.55 times Node's requests per second; on the app with the most guards and interceptors per request they were no faster than Node.

## Looks like Nest {#looks-like-nest}

### The cats sample, unchanged {#the-cats-sample-unchanged}

[`sample/01-cats-app`](https://github.com/nestjs/nest/tree/41d2d064e13c48999ef71f60cbefd6e549b88012/sample/01-cats-app) from nestjs/nest, as it is at the corpus commit. A guard reading metadata through `Reflector`, the sample's own `ParseIntPipe` class, a global `ValidationPipe` with a class-validator DTO, and two `APP_INTERCEPTOR`s:

```ts [sample/01-cats-app/src/cats/cats.controller.ts, lines 9-33]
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

```ts [sample/01-cats-app/src/common/guards/roles.guard.ts, lines 5-21]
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

Built with `nest-ultrafast build --app <sample>` (a 2,782,960-byte executable on macOS arm64, Apple M5, 2026-12-14; 1,528,016 bytes with `--native`) and run, it answers as the real app does; the corpus compares it with real Nest on 20 cases in each mode and all 20 match (the `Date` header is left out below):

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

The list is wrapped in `{ data }` by the sample's `TransformInterceptor`; `abc` fails the sample's own pipe; and the create is a 403 because the sample never sets `request.user`, so `RolesGuard` refuses every `POST` (it runs before `ValidationPipe`, as in Nest). The logging interceptor's `Before...` / `After... 0ms` lines go to stdout, as on Node.

What a handler becomes, from the TypeScript to the lowered program and the Rust it prints, is under [How it works](./how-it-works#translate-nest-semantics); what the build refuses, under [When the build fails](./getting-started#when-the-build-fails).

## FAQ {#faq}

**Can I run my existing `dist/main.js` with it?**\
No. nest-ultrafast is not a JavaScript engine. It reads the TypeScript sources and the type checker's view of them, and lowers what it understands to a program of its own, which it attaches to a prebuilt engine (the default) or prints as Rust (`--native`). Whether the binary should also embed a JavaScript engine for npm packages' code is what the [JS-interop spike](https://github.com/junjuny0227/nest-ultrafast/blob/main/docs/design/js-interop-spike.md) measured: it can run pure packages, at a cost in size or speed, but none of Node's I/O, and its recommendation is not to make that the next milestone ([Roadmap](./roadmap#next)).

**What happens to code it does not understand?**\
The build fails with a located `NUxxxx` diagnostic. It never emits a binary that silently differs; the few request shapes the runtime cannot parse yet get a logged 500 and are [documented](./diagnostics#requests-the-build-cannot-see).

**Which versions?**\
Tested against NestJS 12.6.3 (and 12.6.2, since M16 12.5.0, and since M18 every release from 12.0.0 that changed what the subset does, with a daily drift job at 12.0.1) with `@nestjs/platform-express` on Express 5.3.0 (5.2.1 below 12.2.0), since 0.18.0 (M23) also `@nestjs/platform-fastify` on Fastify 5.12.8, TypeScript 6.0.3, class-validator 0.15.1 and class-transformer 0.5.1. Since 0.2.1 the build checks Nest core, Express, rxjs, class-validator, class-transformer and each supported package, and accepts the tested version up to the next major (0.x: the next minor): NestJS `>=12.0.0 <13.0.0` (since 0.13.0 (M18); `>=12.5.0` from 0.10.0 to 0.12.0; `>=12.6.2` in 0.9.0), the rest as in [Packages](./packages#version-policy); a daily workflow difftests the newest versions inside the ranges. TypeScript is the frontend's own (6.0.3); since 0.3.0, a tsconfig of an app on TypeScript 5 is read with TypeScript 5's rules ([TypeScript versions](./getting-started#for-nest-developers)). The default app of `nest new` was checked with `@nestjs/cli` 12.0.15. CI runs on Node.js 22.24.0; the real-app corpus run used Node.js 26.15.0, the benchmark Node.js 26.13.0 (24.21 for the 2026-12-13 run), and the difftest numbers on this page were taken on Node.js 26.15.0.

**Do I need Rust?**\
No. `npm i -D nest-ultrafast` brings a prebuilt CLI and engine for the machine, and the default build attaches the app to that engine. Only `--native` builds need cargo, for every app, and a checkout.

**Does it run on Windows?**\
Not in M8: the runtime does not handle shutdown signals there yet, so `enableShutdownHooks()` would never run the hooks. Use WSL2, where the Linux packages work, or Docker ([Docker](./deployment#docker)).

**Is it faster?**\
On [the benchmark](./benchmarks) (three apps on PostgreSQL through Prisma and TypeORM, one machine): the default build is ready about 13 times sooner and uses about 4.7 times less memory idle and 8 to 9 times less under load than Nest on Node; its throughput, bounded by the database, ranges from 0.85 to 1.54 times Node's. Without a database (the 2026-12-13 run) it was 0.84 to 1.55 times, and not faster than Node on the app with the most guards and interceptors per request. The method and its limits are in [bench/README.md](https://github.com/junjuny0227/nest-ultrafast/blob/main/bench/README.md).

**Is this affiliated with NestJS?**\
No. It is an independent project. See [Trademarks](https://github.com/junjuny0227/nest-ultrafast/blob/main/README.md#trademarks).

**What is the license?**\
Apache License 2.0. See [License](https://github.com/junjuny0227/nest-ultrafast/blob/main/LICENSE).

## Where to go next

<div class="nu-cards">
  <a class="nu-card" href="./getting-started.html"><strong>Getting started</strong><span>Install nest-ultrafast as a devDependency, check and build a Nest app, run the binary.</span></a>
  <a class="nu-card" href="./overview/controllers.html"><strong>Overview</strong><span>Controllers, providers, modules, pipes, guards, interceptors: what translates and what fails the build.</span></a>
  <a class="nu-card" href="./how-it-works.html"><strong>How it works</strong><span>Frontend, JSON IR, translator and runtime, and why the layers are split that way.</span></a>
  <a class="nu-card" href="./features.html"><strong>Supported features</strong><span>Everything that translates, by topic, with the release that brought it.</span></a>
  <a class="nu-card" href="./diagnostics.html"><strong>Diagnostics</strong><span>Every <code>NUxxxx</code> code, with real compiler output.</span></a>
</div>
