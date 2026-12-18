---
title: Roadmap
description: The nest-ultrafast milestones - what is done and what comes next.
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

11. **M5**, official packages, one module each, closed on 2026-12-15. The package layer, `@nestjs/serve-static`, `@nestjs/cache-manager` and `@nestjs/event-emitter` (corpus 8/39 build, 6 match). Later packages came with the runs the real-app corpus chose: `@nestjs/swagger` in M10, `@nestjs/jwt` and `@nestjs/passport` in M11. What M5 left out is listed under [Next](#next).
12. **M9**, real applications, closed on 2026-12-15 after three releases. The first part, released in 0.2.0:
    - the default app of `nest new` builds unchanged and matches real Nest in both modes, with [`@nestjs/observe`](./packages#nestjs-observe) reproduced unconnected (it never sends telemetry; what would connect it fails at build or at startup) and `NestFactory.create()` options read one by one ([`NU0006`](./diagnostics#nu0006));
    - [`@nestjs/config`](./packages#nestjs-config) (difftested on 12.1.1) with real `.env` files and `process.env` semantics, and `process.env.NAME` in translated code;
    - the difftest grew to 15 apps, 656/656 in both modes, `difftest/observe.mjs` compares Observe's log lines (6/6), and a CI workflow scaffolds a fresh app with the newest `@nestjs/cli` 12.x on every push and daily.

    The corpus stayed at 8/39 build, 6 match: the one sample that uses `@nestjs/config` (`39-file-storage`) still needs `@nestjs/storage` and more, and the `nest new` app is not a sample.

    Released in 0.2.1: a [tested-range version policy](./packages#version-policy). Every supported package, the packages it runs and Nest core accept their tested version up to the next major (0.x: the next minor) instead of one exact version, Nest core as `>=12.6.2 <13.0.0` ([compatibility](./compatibility#what-the-behavior-is-compared-against)), and a [daily drift workflow](./verification#the-drift-workflow) difftests the newest versions inside the ranges in both modes.

    Released in 0.3.0: the [real-app corpus](./verification#the-real-app-corpus), 42 NestJS apps from GitHub pinned by commit, `nest-ultrafast check --json` for it, and [this round](#this-round). **None of the 42 builds yet**: making them build is what M10, M11 and [Next](#next) continue.

## The 0.3.0 round {#this-round}

The owner decided this round on 2026-12-14, from the real-app corpus. It is done and released in 0.3.0:

13. **Cheap fixes first, then the real-app corpus measured again.**
    - An app that installs TypeScript 5 has its tsconfig read with TypeScript 5's defaults and rules, and the `TS5069` bug (`declarationMap` kept under `composite: false`) is fixed ([`NU0000`](./diagnostics#nu0000)).
    - The tsconfig and the entry file are chosen the way `nest build` and `nest start` choose them: `tsConfigPath`, solution-style tsconfigs, the entry mapped back from the build output, Nest monorepo projects ([`NU0008`](./diagnostics#nu0008)). The frontend runs with a 16 GB heap limit.
    - The `main.ts` forms real apps use ([the list](./diagnostics#nu0006)): CORS, the port and host from `process.env` or `ConfigService`, `app.get()`, Nest's `Logger` and `useLogger()`, `bootstrap().catch()`, a bootstrap that is a `const` arrow function or imported. The difftest grew to 23 apps, 752/752 in both modes, and `difftest/startup.mjs` compares the startup itself (49/49).
    - The corpus, measured again at `1012db9`: 12 of the 13 apps whose own `tsc` passes get past `NU0000`, none stops at `NU0008`, 7 get past `main.ts` into their modules, and still 0 of 42 build ([the numbers](./verification#the-real-app-corpus)).
14. **A JavaScript-interop spike**: can a JavaScript engine inside the binary run real npm packages' code, and at what cost? Measured on an Apple M5 against Node 26.13.0 and written up in [docs/design/js-interop-spike.md](https://github.com/junjuny0227/nest-ultrafast/blob/main/docs/design/js-interop-spike.md):
    - QuickJS, Boa and V8 embedded in a Rust host each matched Node on 34 of 35 differential cases with zod, uuid, bcryptjs, jsonwebtoken and helmet (jose needs WebCrypto, which none has), but only with shims for nine Node built-ins;
    - QuickJS adds 1.9 MB and runs package code 4 to 19 times slower than Node (0.11 to 0.49 of Node's requests per core on package-heavy routes); V8 serves 1.1 to 1.4 times Node's requests per core (per call up to 2.7 times slower than plain Node, a valid zod parse) but adds 44 MB; Boa adds 10.8 MB and is 10 to 110 times slower;
    - no engine brings Node's API: of the 410 npm packages the corpus apps call, 120 need Node's I/O and 5 are native addons, and only 1 of 41 apps calls nothing but pure or shimmable packages;
    - Node itself as one file (a Node single executable application) is 148 MB, ready in 118 ms, idle at 96 MiB, and runs everything.

    Its recommendation: **do not make JS interop the next milestone**. If it is wanted anyway, the smallest milestone that pays is QuickJS for pure packages only, with every other import a located `NU0010`.
15. **Not that round: package-by-package support** (Swagger first). `@nestjs/swagger` blocks the most apps (32 of 41), but supporting it alone moves no app to a build.

## M10: the core blockers of the real apps {#m10}

The owner weighed the two inputs of the 0.3.0 round (interop would be an upper bound that an engine embedded in the binary does not reach) and decided on 2026-12-15: first the core features the 7 real apps that reach their modules all need, then the official packages one by one, starting with `@nestjs/swagger`'s decorators. It is done and released in 0.4.0:

16. **The core blockers**, each with a difftest app of its own, compared with real Nest in both modes: route parameters (`createParamDecorator()`, `ParseUUIDPipe`, parse-pipe options; `params-custom`), `Logger` fields of providers and controllers (`logger-providers`, and `difftest/logs.mjs` for their lines), everyday syntax (`?.`, destructuring, defaults, spreads, loops, `switch`, `typeof`, `instanceof`; `syntax`), the module scope and class shape (module `const`s, enums and functions, constructor bodies, getters, statics, inheritance; `module-scope`), `try`/`catch`/`finally` and errors that are no `HttpException` (`exceptions`), and `@Req()`/`@Res()` with Express 5's responses (`req-res`). The forms that stay out are located diagnostics ([`NU0003`](./diagnostics#nu0003), [`NU0004`](./diagnostics#nu0004), [`NU0007`](./diagnostics#nu0007)).
17. **[`@nestjs/swagger`](./packages#nestjs-swagger)'s decorators**, metadata only, under the version policy (`>=12.1.3 <13.0.0`; `swagger`). `SwaggerModule.setup()` stays [`NU0006`](./diagnostics#nu0006).
18. **The real-app corpus measured again** at `544d7df`: the 7 apps went from 1,992 to 1,095 diagnostics, still 0 of 42 build, and 344 `NU0004` that the removed ones hid surfaced ([the numbers](./verification#m10-the-7-apps)). The difftest grew to 30 apps, 1104/1104 in both modes.

## M11: authentication {#m11}

The owner chose the next run on 2026-12-15 from the M10 measurement: authentication first, then reading caught errors and the swagger over-rejections. It is done and released in 0.5.0:

19. **[`@nestjs/jwt`](./packages#nestjs-jwt)** with HMAC secrets (HS256, HS384, HS512): jsonwebtoken 9 ported to the runtime and compared with it in Node, 9.0.2 checked as well; `JwtModule.registerAsync()` with factories that call `config.get()` on the `ConfigService` they inject, which application factories can do too now (`jwt`).
20. **[`@nestjs/passport`](./packages#nestjs-passport)** with passport-jwt and passport-local strategies, `AuthGuard('name')` and the guards that extend it (`canActivate`, `handleRequest`), `req.user` (`passport`).
21. **Caught errors, exact or refused**: `e.message`, `String(e)` and `logger.error('failed', e)` answer Node's text where the binary knows it and a 500 with a log line where V8 wrote it; printed without V8's stack frames, a documented [difference](./compatibility#behavior-that-is-not-reproduced) (`caught-errors`). Of the 186 `catch` clauses in the 7 module-reaching corpus apps, 129 (69%) now use the caught error only in supported ways, up from 56 (30%) (static TypeScript scan at `37af86c`). `payload.sub` on a value typed `any` reads the property, or is refused where V8 would give a string's method.
22. **The `@nestjs/swagger` argument over-rejections**: shorthand properties, spreads, array elements, `+` of strings and numbers, spreads of array-literal constants.
23. **The real-app corpus measured again** at `db01ad0`: the 7 apps went from 1,095 to 1,042 diagnostics, the other 34 from 302 `NU0010` to 39, still 0 of 42 build ([the numbers](./verification#m11-the-7-apps)). The difftest grew to 33 apps, 1379/1379 in both modes; JSON Web Tokens are compared by verifying them, not masked ([how](./verification#json-web-tokens)).

## M12: the JavaScript standard library {#m12}

The owner decided on 2026-12-15 the next five runs, in order, each released on its own once verified: the JavaScript standard library, Prisma and TypeORM, the core bootstrap calls in `main.ts`, e-invoice-eu end to end, and `@nestjs/schedule` and `@nestjs/throttler`. M12 is done and released in 0.6.0:

24. **One registry of standard library calls**, matched by the declaration TypeScript gives the callee (never by its name), with one IR node (IR 22) and one LIR op (LIR 16) for all of them and the semantics in the runtime both backends link ([how it works](./how-it-works)).
25. **Strings, numbers and `Math`** (`stdlib-strings`): the string methods that need no locale data or regular expression, `toFixed`/`toPrecision`/`toString(radix)` digit for digit, `Math.round` and its neighbours, `Number.*`, the URI functions.
26. **`Date`** (`stdlib-date`): exact in UTC, V8's ISO parser ported; local time only where the zone is UTC, else a logged 500 ([why](./compatibility#behavior-that-is-not-reproduced)).
27. **`Map`, `Set` and iteration** (`stdlib-collections`): iteration that stays live while the collection changes, as in V8.
28. **Arrays, `Object` and `JSON`** (`stdlib-arrays`): array methods with callbacks, a port of V8's TimSort, `Object.*`, `JSON.stringify` with a replacer and an indent.
29. **Node's built-ins** (`stdlib-node`): `createHash`/`createHmac`, `randomBytes`, `Buffer`, `node:path`, `URL`, `URLSearchParams`, `Promise.allSettled`/`race`.
30. **The real-app corpus measured again** at `74bf5e1`: the 7 apps went from 1,042 to 905 diagnostics; 265 sites cleared against an estimate of 266, and the bodies they stopped now reach Prisma, TypeORM and regular expressions; still 0 of 42 build ([the numbers](./verification#m12-the-7-apps)). The difftest grew to 38 apps, 3900/3900 in both modes.

Regular expressions, the scope's sixth part, were not built: they keep a precise refusal. [What is supported and refused](./compatibility#standard-library).

## M13: Postgres and TypeORM {#m13}

The second of the owner's five runs, Prisma and TypeORM as wide as possible. The TypeORM half is done and released in 0.7.0; Prisma waited for the owner's decision and followed in [M14](#m14):

31. **A Postgres client in the runtime that behaves like node-pg 8**: its protocol choice (a simple query without parameters, `Parse`/`Bind`/`Describe`/`Execute`/`Sync` with them), SCRAM-SHA-256 and MD5, pg-pool's reuse and idle timeout, pg-types' parsers (`int8` as a string, dates, JSON, arrays), on the one tokio runtime the server uses, so a request waiting for the database lets others run ([how it works](./how-it-works)).
32. **`TypeOrmModule` with the postgres driver** (`orm-typeorm-basic`, `orm-typeorm-root`): `forRoot()`/`forRootAsync()`, `DataSource` injected by type or `@InjectDataSource()`, `dataSource.query()`, TypeORM's startup statements and the pool closed at shutdown.
33. **Entities and finds** (`orm-typeorm-read`): entity classes read at build time, `forFeature()`, `@InjectRepository()`, `find*`/`count*`/`exists*` with `select`, `where` and its operators, `order`, `skip`, `take`.
34. **Writes and migrations** (`orm-typeorm-write`, `orm-typeorm-migrate`): `create`, `merge`, `save` (with TypeORM's load, change detection and transaction), `insert`, `update`, `delete`; `migrationsRun` with migration classes and `join(__dirname, '<glob>')`.
35. **Query builders** (`orm-typeorm-qb`): selects, where strings and parameters, joins of relations, ordering, paging (TypeORM's two-query form with joins), counts, raw results, builder inserts, updates and deletes.
36. **typeorm 0.3.x and 1.x.** The corpus installs both (0.3.31 and 1.1.3); every slice compared their Node oracles, and the binary follows the installed major where they differ (five forms, listed under [Known differences](./compatibility#typeorm)). pg's floor is 8.21.0, the version scrape-dojo installs.
37. **The difftest compares the database too**: each app gets a fresh copy of one seeded PostgreSQL 18.7 per side, and every statement each side sent and the tables' contents afterwards are compared, not only the responses ([how](./verification#a-database)). The difftest grew to 44 apps, 4078/4078 in both modes.
38. **The real-app corpus measured again** at `4119e9d`: the 7 apps went from 905 to 836 diagnostics; all 120 TypeORM sites the scope found went (113 cleared, 7 reported again precisely) and 51 surfaced, 46 of them precise TypeORM refusals; still 0 of 42 build ([the numbers](./verification#m13-the-7-apps)).

## M14: Prisma 7 {#m14}

The other half of the owner's second run. On 2026-12-16 the owner decided how to run Prisma: through its own query compiler, the Rust crate the generated client ships as WebAssembly, linked into the engine at the client's engine hash, accepting a higher Rust version and a larger engine, and with no cargo feature that leaves it out of the engine. Done and released in 0.8.0:

39. **Prisma's `query-compiler` crate** at engine `d1b3f37`, the engine of the 7.10.1 client, Postgres only. The Rust version nest-ultrafast builds with rose from 1.88 to **1.89**, the lowest that builds it (measured: 1.88 fails in `uuid` 1.29.3), and the engine from 4,771,552 to 12,093,904 bytes at `9bd2716` ([how it works](./how-it-works)).
40. **The client's TypeScript ported**: query serialization and parameterization (the SQL differs without it), the plan interpreter, adapter-pg's conversions and errors, the data mapper and the value generators, so `@prisma/client`, `prisma` and `@prisma/adapter-pg` must be exactly 7.10.1; Prisma 6.x and 5.x, which run another engine, are refused by version.
41. **The client and model reads** (`orm-prisma-read`): a class that extends `PrismaClient` with `super({ adapter: new PrismaPg(...) })`, `$connect`/`$disconnect`, `findUnique`, `findFirst`, `findMany`, `count` with filters, `select`, `orderBy`, paging.
42. **Relations and the other reads** (`orm-prisma-relations`): `include`, nested `select`, `omit`, relation filters, `_count`, `aggregate`, `groupBy`, `cursor`, `distinct`, Decimal and Bytes; a level's child queries start at once, as Node starts them.
43. **Writes, errors and raw SQL** (`orm-prisma-write`): `create`, `update`, `upsert`, `delete` and their `Many` forms with nested writes and the client's internal transaction, `now()`, `uuid()`, `cuid()`, `PrismaClientKnownRequestError`, `$queryRaw`/`$executeRaw` and `Prisma.sql`.
44. **Interactive transactions** (`orm-prisma-tx`): `$transaction(async (tx) => ..., options)` with isolation levels, `maxWait` and `timeout`. The callback is the first **function value passed to package code** (IR 23 / LIR 17): it runs later, on a copy of the method's variables, so it may read only variables the method never assigns again.
45. **Native builds stay fast without Prisma**: the runtime's `prisma` cargo feature is on in the engine always and in a `--native` build only for an app that calls Prisma (a cold `hello-world` builds in 18 s, 65 s with the feature).
46. **The difftest grew to 48 apps**, 4259/4259 in both modes; **the real-app corpus measured again** at `57473f4`: the 7 apps went from 836 to 762 diagnostics, canvhq from 149 to 82 (84 Prisma sites cleared against an estimate of 67, 21 surfaced); still 0 of 42 build ([the numbers](./verification#m14-the-7-apps)).

## M15: the bootstrap as application code {#m15}

The third of the owner's five runs, the core bootstrap calls in `main.ts`, which stopped 21 of the 41 measured apps. Done and released in 0.9.0:

47. **The corpus cache moved outside the repository**, to `~/.cache/nest-ultrafast/corpus-real` (`NEST_ULTRAFAST_REAL_CACHE` or `run.mjs --cache` move it), behind a guard that refuses a cache under a `node_modules` holding types or packages the apps import; the version check now reads a package's dependencies from its real path, as Node loads them (pnpm layouts). The 4 `NU0000` the in-repository cache had caused went away.
48. **The bootstrap is application code** (`bootstrap-code`): the entry file's statements are one async function, `bootstrap()` and the functions it calls are ordinary functions, and the application `NestFactory.create()` returns is a **value** that helpers take and return; `NestFactory.create()` and the methods of `app` run where the code calls them. What shapes the routes (`useGlobal*()`, `setGlobalPrefix()`, `enableShutdownHooks()`) stays fixed when the binary is built, and the binary checks at `listen()` that each such call ran exactly once, in source order, or refuses the start naming it ([how it works](./how-it-works)). IR 24 / LIR 18.
49. **Express's layer** (`express-settings`, `express-defaults`): `trust proxy` (proxy-addr ported), `x-powered-by`, `etag`, `query parser`, `@Ip()` and `req.ip`/`ips`/`protocol`/`secure`/`hostname`, `bodyParser: false`, `rawBody: true`, `useBodyParser()` and the body parsers of express and body-parser with their options, `useStaticAssets()`.
50. **The application's own LoggerService** (`bootstrap-app-logger`, `-routes`): `app.useLogger(app.get(AppLogger))` or `app.resolve()`, Nest's own startup lines included, where Nest's order of them is fixed; a logger object as the `logger` option and `bufferLogs` with several modules are refused, because Nest's `InstanceLoader` lines then come in the order its injector settles each module.
51. **Application middleware** (`middleware`): `app.use([path, ]fn)` of the application's functions with Express's `req`, `res` and `next`, [helmet](./packages#helmet) 8 (run when the application is built, replayed on every request) and [cookie-parser](./packages#cookie-parser) 1.4 (ported, compared with Node on 4,000 generated headers).
52. **The difftest grew to 54 apps**, 4383/4383 in both modes, with 68/68 startup scenarios and 10/10 logger runs; **the real-app corpus measured again** at `920252b`: 21 of 41 apps now reach their modules (7 before), and the bootstrap's diagnostics went from 322 to 296; still 0 of 42 build ([the numbers](./verification#m15-the-bootstrap)).

## M16: e-invoice-eu's Nest layer {#m16}

The fourth of the owner's five runs. The scope report ran e-invoice-eu, the closest real app (32 diagnostics, no services), under real Node first: its routes are thin Nest code over its workspace library `@e-invoice-eu/core` and about 110k lines of npm JavaScript (xlsx, pdf-lib, xmlbuilder2, ajv with code generated at run time, js-yaml, jsonpath-plus). So M16 builds the Nest layer and leaves the library a located refusal. Done and released in 0.10.0:

53. **Floors at Nest 12.5.0 and `@nestjs/swagger` 12.1.2**, the releases e-invoice-eu installs. A later release in the range that changed what the subset does is reproduced as the newer one; under an older installed release each form that answers differently is refused, naming both versions (a global prefix `exclude` entry ending with `/` before core 12.6.1, `getSchemaPath()`/`refs()` arguments that throw before swagger 12.1.3), and multer's differences follow the installed release. A daily **`floor` drift job** runs the whole difftest in both modes at those releases (4,327/4,327 in 53 apps per mode at `0c6aa64`, `bootstrap` refused for its trailing slash) ([packages](./packages#version-policy)).
54. **Nest's ExceptionsZone** (`zone-*`): a constructor or factory that throws in `NestFactory.create()`, or a synchronous method of the application that throws (`app.set()`, `useBodyParser()`, ...), ends the start as Nest does: status 1, the buffered log lines flushed, and neither the `catch` around `create()` nor the `.catch()` handler run; under `abortOnError: false` the application's `catch` gets the error. A throw while the files load exits 1.
55. **Swagger setup** (`swagger-setup`, `sample-11-swagger`): `DocumentBuilder`, `createDocument()` and `SwaggerModule.setup()` with arguments known when the application is built, and the compiler plugin under the tsc builder. The build runs the application's modules in Node (`NestFactory.create(AppModule, { preview: true })`) twice and refuses a document that differs between the runs; the binary serves the document, its JSON and YAML, Swagger UI and swagger-ui-dist's files byte for byte, from one zstd frame (about 1.8 MB more in an engine binary, 2.1 MB with `--native`) ([how it works](./how-it-works#swagger-setup)).
56. **File uploads** (`multer`, `sample-29-file-upload`): the interceptors, `@UploadedFile(s)`, `MulterModule` and `ParseFilePipe` over ports of multer 2.5.0, busboy 1.6.0 and append-field, compared with Node on 3,607 bodies and 2,400 requests at six releases ([packages](./packages#multer)).
57. **e-invoice-eu's own forms** (`einvoice-nest`, `sample-19-auth-jwt`): the request destructured or passed to an application method, `response.statusCode`, `array[i] = value`, `providers: [Logger]`, a class that extends `ConfigService`, several `ConfigModule.forRoot()`, `res.send(buffer)`; a library's code is named in its diagnostic. IR 29 / LIR 23.
58. **The difftest grew to 65 apps**, 4677/4677 in both modes, with 93/93 startup scenarios and 11/11 logger runs (at `3c448bd`); the official samples `11-swagger` and `19-auth-jwt` now pass `check` (10 of 39); **the real-app corpus measured again** at `a68bfa5`: the 40 apps went from 11,300 to 11,205 diagnostics, still 21 reach their modules, and e-invoice-eu went from 32 to 12, every one a located refusal of its library; still 0 of 42 build ([the numbers](./verification#m16-e-invoice-eu)).

**The library question.** A read-only spike compiled `@e-invoice-eu/core` as application code (at `53df612`): it compiles with two small frontend changes, but no route runs on it, not even startup, which builds an ajv validator (2,434 lines of ajv and 9 validators generated with `new Function`). Mapped to its sources, e-invoice-eu goes from 32 to 52 diagnostics, 25 of the 28 new ones one language gap (methods of classes created with `new`); every function of the library gives 268 there (197 language, 48 npm calls as a lower bound). Compiling the npm JavaScript itself does not work either: 194 of the 1,554 functions Node ran compile clean (12%). The packages pay little elsewhere (xlsx, pdf-lib and jsonpath-plus are imported by no other corpus app, ajv by 3, js-yaml by 6), so there are no package ports for e-invoice-eu now: the library's language features (methods of `new`-created classes 674 diagnostics in 9 apps, computed keys 386 in 17, RegExp 140 in 15, class values 90 in 19) go into the core backlog by their corpus numbers, and the library is measured again once they land (the spike estimates 2 to 3 milestones for startup and 7 routes).

## M16b: `FileTypeValidator` reading the file's bytes {#m16b}

The last blocker of the official sample `29-file-upload`, in the owner's order before M17. Done on `main`, not released yet:

59. **A Rust port of file-type 22.3.0's `fileTypeFromBuffer()`** in the runtime (about 2,700 lines): the detector in file-type's order with its quirks (the zero-filled sample of 4,100 bytes, restarts after a BOM or an ID3 tag, the TIFF, PNG, EBML and ASF walks, ISO 9660 at byte 32,769), gzip as its constant mime, and the ZIP reader of @tokenizer/inflate 0.6.1 over the `miniz_oxide` inflater; compared with file-type in Node on 92,543 inputs and the inflater on 150,000 deflate streams, with no difference under Node 26 and 22 ([how it works](./how-it-works#file-types-from-the-bytes)).
60. **`FileTypeValidator` without `skipMagicNumbersValidation`** (`multer`, `sample-29-file-upload`): the detected type, `fallbackToMimetype`, `overrideMimeType` (the handler sees the detected type), `errorMessage` and Nest's messages, and a narrow regular expression `fileType` (a literal without flags, of letters, digits, `-`, `_`, space, `.`, `\/`, `\.`, alternatives, and `^` or `$` at their ends). file-type is accepted at exactly 22.3.0, the version every supported `@nestjs/common` pins ([packages](./packages#version-policy)). IR 30 / LIR 24.
61. **`29-file-upload` passes `check` unchanged**: 11 of 39 samples at `7394b20`, and its copy, the sample's sources unchanged but the port, matches (20/20). The difftest has 4708/4708 cases in 65 apps in both modes (at `6102550`); the engine grew by 66,736 bytes. No measured real app uses `FileTypeValidator`, so the real-app corpus was not measured again.

## Next

In the owner's order, toward the goal M9 opened: real applications that build unchanged (0 of 42 so far), and the 39 official samples (11 pass `check`).

- **Before M17**: done. `FileTypeValidator` reading the file's bytes is [M16b](#m16b) (on `main`, not released yet), and the benchmark on apps with a database (Prisma and TypeORM on Postgres) was measured at `374c06a`, see [Benchmarks](./benchmarks).
- **M17: `@nestjs/schedule` and `@nestjs/throttler`**, the packages that block the most apps (24 and 18).

Also open: **the HTTP layer** (request-target bytes Node accepts and hyper refuses, a raw `<`, `>`, a backtick in the path or a `"` in the query, answer an empty `400` instead of being routed: [compatibility](./compatibility); accepting them means handling the request line in front of hyper); **what M16 left** (`validate` of `ConfigModule.forRoot()` as application code, a pure Swagger option function such as `operationIdFactory`, the `@nestjs/swagger/plugin` spelling, `DocumentBuilder` arguments joined with `+`, tsconfig `paths`, a document a helper returns; multer's `fileFilter` and storage engines); **the bootstrap forms M15 left** (a logger object as the `logger` option and the application's logger with `bufferLogs` in several modules, which need Nest's `InstanceLoader` order, loggers that extend `ConsoleLogger`; **exception filters** and `enableVersioning()`; `process.on()`; express-rate-limit, compression and helmet 9); **Prisma 6** (openclockwork on 6.19.3 and now orderrestro, 612 version refusals in its modules: it would mean embedding Prisma 6's whole Rust engine, a second and larger one; until then such an app has to move to Prisma 7.10.1); **the TypeORM leftovers** (46 sites at M14, 45 of them in scrape-dojo: the sql.js and MySQL options its configuration can choose, column `transformer`s, `DataSource.getRepository()`; refused only when called: relations loaded with an entity and cascades); **regular expressions** and **Node I/O** (`node:fs`, `fetch`); **cheap auth leftovers** (passport-anonymous, `AuthGuard([...])` with several strategies, a caught error passed to an application helper or stored); **what M5 left out** (`forRootAsync()`/`registerAsync()` of its three packages, `renderPath`, `setHeaders`, `transformIndexHtml`, regular expressions in `exclude`, cache stores, wildcard or async listeners).

Later: other HTTP adapters (Fastify), WebSockets and microservices, view engines, server-sent events and standalone application contexts; growing the **corpus** of nestjs/nest sample apps that build and pass, and the **compat ledger** of nestjs/nest's own tests; Windows, once the runtime handles its shutdown signals ([why not yet](./deployment#platforms)).

## The compatibility ledger

The difftest checks apps written for it. The ledger will check nest-ultrafast against **nestjs/nest's own test suite** (`packages/*/test` and `integration/*`), at the same pinned commit as the corpus. Nothing has been ported yet, and no tests have been counted, so it gives no totals. The plan:

1. **Inventory**: list the test files and cases at the pinned commit, with real counts.
2. **Classify** each case as in scope (behavior a translated app shows over HTTP) or out of scope (Node-only internals), each with a written reason.
3. **Port** in-scope cases: integration tests become difftest apps and cases; unit tests become Rust tests that cite the original file and test name.
4. **Ledger**: one file per package or suite, each entry with its status (`not_ported`, `ported_pass`, `ported_fail`, `out_of_scope`), and a summary computed from those files, never written by hand.

Tests for a feature are ported when the feature is built, so the ledger shows what is missing as well as what is done.
