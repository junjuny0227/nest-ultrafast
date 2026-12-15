---
title: Packages
description: The official NestJS packages nest-ultrafast supports, their tested version ranges, what is translated, and how a package is added.
---

# Packages

Since M5, official packages are supported one by one, each by a module of its own. Six are supported today, two of them since M9 (released in 0.2.0) and `@nestjs/swagger`'s decorators since M10 (on `main`, not released yet):

| Package | Versions | What runs with it (checked) |
| --- | --- | --- |
| `@nestjs/serve-static` | `>=12.1.1 <13.0.0` | `express` `>=5.3.0 <6.0.0` (as the core), `serve-static` `>=2.2.1 <3.0.0`, `send` `>=1.2.1 <2.0.0`, `mime-types` 3.0.2 and `mime-db` 1.54.0 exactly |
| `@nestjs/cache-manager` | `>=12.0.5 <13.0.0` | `cache-manager` `>=7.2.9 <8.0.0`, `keyv` `>=5.6.0 <6.0.0` |
| `@nestjs/event-emitter` | `>=12.0.3 <13.0.0` | `eventemitter2` `>=6.4.9 <7.0.0` |
| `@nestjs/config` | `>=12.1.1 <13.0.0` | `dotenv` `>=18.0.3 <19.0.0`, `es-toolkit` `>=1.53.1 <2.0.0` |
| `@nestjs/observe` | `>=0.3.30 <0.4.0` | nothing it sends: it is reproduced unconnected |
| `@nestjs/swagger` | `>=12.1.3 <13.0.0` | nothing: its decorators only record metadata, which the build leaves out |

Every other package fails the build with [`NU0005`](./diagnostics#nu0005) where it is used.

## Version policy

**A tested range, up to the next major** (owner decision; since 0.2.1). A package's support is written against, and difftested with, one version. That version is the floor of its range, and the range runs up to, not including, the next major; for a 0.x package, up to the next minor, since semver lets a 0.x minor break. The packages a support runs and reproduces are checked the same way, each resolved where Node loads it, and so is [Nest core](./compatibility#what-the-behavior-is-compared-against) (`>=12.6.2 <13.0.0`). A version below the floor was never compared, and a next major is where breaking changes are announced: both, and any prerelease (`13.0.0-beta.1`), fail the build with [`NU0010`](./diagnostics#nu0010) where the package is used, rather than produce a binary that may answer differently:

```txt
error[NU0010]: @nestjs/serve-static 12.0.0 is installed; nest-ultrafast supports >=12.1.1 <13.0.0
  --> src/app.module.ts:4:21
   = help: nest-ultrafast supports @nestjs/serve-static >=12.1.1 <13.0.0, @nestjs/cache-manager >=12.0.5 <13.0.0, @nestjs/event-emitter >=12.0.3 <13.0.0, @nestjs/observe >=0.3.30 <0.4.0, @nestjs/config >=12.1.1 <13.0.0, @nestjs/swagger >=12.1.3 <13.0.0
```

**Newer versions inside a range are difftested every day.** The [drift workflow](./verification#the-drift-workflow) installs the newest version inside every range, with no lockfile, and runs the difftest in both build modes; a release that answers differently turns it red the day it is published. The fix is then support for the new behavior, or a ceiling below that release.

**Two exact pins: `mime-types` 3.0.2 and `mime-db` 1.54.0.** The runtime's Content-Type table is generated from them, and a newer `mime-db` changes the types of extensions no difftest requests, so any other version fails the build (and the drift workflow, the day it is published) instead of answering an old type. Updating means regenerating the table and moving the pin.

::: warning Changed since 0.2.0
In 0.2.0 every package except `@nestjs/observe` was pinned to one exact version, and Nest itself was not checked. With the ranges, a newer patch or minor of a supported package or of a package it runs (for example a `keyv` 5.6.1 under `cache-manager`'s `^5.6.0`, which a lockless install would take) no longer fails the build. In turn, an app on NestJS 12.0 to 12.6.1, which 0.2.0 built, now fails with `NU0010` at `NestFactory.create()`: those versions were never tested. Updating `@nestjs/*` to 12.6.2 or later within 12.x is the fix.
:::

`@nestjs/observe` had its range first (0.2.0): `nest new` writes `^0.3.0`, and Observe had 35 releases in 90 days, so an exact pin failed every freshly scaffolded app within days of a release. Besides the drift workflow, what is reproduced is compared by `difftest/observe.mjs` on every run, and by a CI workflow that scaffolds a fresh app with the newest `@nestjs/cli` 12.x on every push and daily.

## @nestjs/serve-static

`ServeStaticModule.forRoot(...options)` with `rootPath` (also computed from `__dirname` or `import.meta.url`), `serveRoot`, `useGlobalPrefix`, `exclude` and the `serveStaticOptions` of `express.static` (`fallthrough`, `redirect`, `index`, `extensions`, `dotfiles`, `etag`, `lastModified`, `cacheControl`, `maxAge`, `immutable`, `acceptRanges`).

The runtime reproduces serve-static 2.2.1 and `send` 1.2.1 byte for byte: content types, `ETag`, `Last-Modified`, `Cache-Control`, conditional requests, ranges, `HEAD`, index files, extensions, dotfiles, directory redirects, path traversal, the `index.html` fallback with `exclude`, and how its errors reach Nest's exception filter or Express's 404. The middleware is mounted where Nest mounts it: after the routes, in `ServeStaticModule`'s `onModuleInit`.

**Not yet:** `forRootAsync()`, `renderPath`, `setHeaders`, `transformIndexHtml`, regular expressions in `exclude`.

## @nestjs/cache-manager

```ts [difftest/apps/cache-manager/src/app.module.ts]
@Module({
  // A global cache whose entries live a minute unless a handler says otherwise.
  imports: [CacheModule.register({ isGlobal: true, ttl: 60_000 }), ItemsModule, StoreModule, LocalModule],
})
export class AppModule {}
```

- `CacheModule.register()` with `ttl` (milliseconds) and `isGlobal`; each `register()` call is a cache of its own.
- The in-memory cache injected as `@Inject(CACHE_MANAGER)` or by the `Cache` class, with `get`, `set`, `del` and `clear`. TTLs and expiry are computed as Keyv computes them.
- `CacheInterceptor` on controllers, handlers or as `APP_INTERCEPTOR` (by class), and `@CacheTTL()` and `@CacheKey()`. Keys come from `request.originalUrl` of `GET` requests; the interceptor sets `X-Cache: HIT` or `MISS`.

**Not yet:** `registerAsync()`, cache stores (`stores`), other `register()` options (`max`, `namespace`, `refreshThreshold`, ...), a `@CacheKey()` factory.

## @nestjs/event-emitter

- `EventEmitterModule.forRoot()` (global by default) with `global`.
- `emit` and `emitAsync` of the injected `EventEmitter2`.
- `@OnEvent()` listeners in providers and controllers with a string event, `priority` and `prependListener`, subscribed at bootstrap in the real loader's order. Each listener is wrapped so that its error is logged and stops nothing.

**Not yet:** wildcards and the other emitter options, `async`/`nextTick`/`promisify` listeners, `suppressErrors: false`, array or symbol events.

## @nestjs/config

```ts [difftest/apps/config/src/app.module.ts]
ConfigModule.forRoot({
  isGlobal: true,
  cache: true,
  envFilePath: ['.env.local', '.env'],
  load: [configuration, databaseConfig],
}),
```

- **Env files, when the binary starts.** `envFilePath` (a path or a list, relative to the working directory), else `.env` of the working directory; files that do not exist are skipped. Each is parsed as dotenv 18.0.3's `parse` does (its regular expression, matched with its backtracking, so the odd cases come out the same; `tests/config.rs` compares it with dotenv on 1,861 generated files). The first file that defines a variable wins, and a variable the process already has (even empty) is kept unless `override: true`. `ignoreEnvFile` skips the files. The files are read where the binary runs, not at build time: a binary deployed with another `.env` reads that one.
- **`process.env.NAME`** in the application's code reads the environment the binary started with plus what the files assigned. Writing it, `process.env` as a whole and a computed name are [`NU0004`](./diagnostics#nu0004).
- **Configuration factories**: `load`, `ConfigModule.forFeature()` and `registerAs(name, factory)` with a string name. A factory is application code, translated like a `useFactory` (the [NU0004 subset](./diagnostics#nu0004)); its value is merged into the one configuration of the process as Nest merges it.
- **`ConfigService`**: `get(path, default)` (the configuration, then `process.env` unless `skipProcessEnv`, then the default; property paths such as `database.port` and `a[0]`; own properties only; `{ infer: true }`) and `getOrThrow()` (Nest's `TypeError`, a 500 from a handler). `isGlobal`, `cache` (changes nothing observable) and `ConfigModule` imported by itself are supported too.
- **In `main.ts`** (since 0.3.0): `app.get(ConfigService)` with `get` and `getOrThrow`, so the port and host of `app.listen()` can come from the configuration (`config.get('PORT')`, `config.get<number>('PORT') || 3000`, `config.getOrThrow('app.port', { infer: true })`), read when the binary starts. A global prefix from the configuration is still a diagnostic: the prefix is part of every route's path, fixed at build time ([`NU0006`](./diagnostics#nu0006)).

**Not yet** ([`NU0010`](./diagnostics#nu0010) where it is written): `expandVariables`, `validate`, `validationSchema` and `validationOptions`, a custom `parser`, a second `forRoot()`, `set()`, `changes$` and the other `ConfigService` members, injecting a namespace by its `KEY` (`@Inject(databaseConfig.KEY)`: inject `ConfigService` and `get('database')` instead), a computed `envFilePath`. Two [known differences](./compatibility#behavior-that-is-not-reproduced) remain: the files are read before any of the application's code runs, and a `ConfigService` created during startup may not yet see another module's configuration.

## @nestjs/observe

```ts [src/app.module.ts (as nest new writes it)]
export const { ObserveModule, ObserveInstrument } = createObserveModule();

@Module({
  imports: [
    ObserveModule.forRoot({
      appKey: process.env.OBSERVE_APP_KEY ?? 'YOUR_APP_KEY',
      appSecret: process.env.OBSERVE_APP_SECRET ?? 'YOUR_APP_SECRET',
      serviceId: 'my-app',
    }),
  ],
  // ...
})
export class AppModule {}
```

The default app of `nest new` wires Nest's APM agent, and `main.ts` passes `instrument: ObserveInstrument` to `NestFactory.create()`. Until someone links a project, the keys are those placeholders and the agent sends nothing; measured with real Nest 12.6.3 and Observe 0.3.30, every response is byte for byte the one of the same app without Observe. What it adds is in the log, and the runtime writes the same lines:

- at startup, `ObserveAgentWorker`'s notice: `Observe is installed but not connected yet: ...` (`LOG`), worded for deployments (`WARN`) when `NODE_ENV` is `production`, or the disabled text with `enabled: false`;
- during a request, `   Trace ID: <id>` at the end of every line of Nest's logger: the request's `x-request-id` when it is 1 to 128 characters of `A-Z a-z 0-9 . _ : -`, else a random UUIDv7, kept across the request's timers;
- without the `instrument` option, an `OperationTraceRegistry` error that the operation "produced no spans" after each request a route handled.

**Never sends telemetry.** Observe's license (source-available since 0.3.21) forbids derivative works that change where telemetry goes, so its sending is neither ported nor faked, and whatever would make it send fails: keys that are not the placeholders, `appKey: process.env.X` with no placeholder fallback (what `npx @nestjs/observe link` writes), the export options (`endpoint`, `otlp`, `openTelemetry`, `forwardLogs`, `runtimeMetrics`, `serviceVersion`, ...), other options, `forRootAsync()`, `createObserveModule()` with options, `TracerService` and `@Objective()` are [`NU0010`](./diagnostics#nu0010) at build. At startup, unless `enabled: false`, the binary resolves the keys as the agent does and stops with exit status 1 if `OBSERVE_APP_KEY` or `OBSERVE_APP_SECRET` holds a key or `OBSERVE_ENDPOINT` is set, naming the variable and never its value.

## @nestjs/swagger

Since M10 (on `main`, not released yet). Its decorators only record OpenAPI metadata (`Reflect.defineMetadata()` under `swagger/` keys, read in its `dist/decorators` source: they register no route, replace no class or method and write no key of Nest, class-validator or class-transformer), so the build accepts them where they are written and leaves them out:

- `@ApiTags`, `@ApiOperation`, `@ApiResponse` and its `@Api*Response` and `@ApiDefaultResponse` shortcuts, `@ApiProperty`, `@ApiPropertyOptional`, `@ApiResponseProperty`, `@ApiHideProperty`, `@ApiParam`, `@ApiQuery`, `@ApiBody`, `@ApiHeader`, `@ApiHeaders`, `@ApiBearerAuth`, `@ApiBasicAuth`, `@ApiCookieAuth`, `@ApiOAuth2`, `@ApiSecurity`, `@ApiExcludeEndpoint`, `@ApiIncludeEndpoint`, `@ApiExcludeController`, `@ApiExtraModels`, `@ApiConsumes`, `@ApiProduces`, `@ApiSchema`, `@ApiExtension`, `@ApiCallbacks`, `@ApiWebhook`, and `getSchemaPath()` and `refs()`;
- on controllers, route handlers, DTOs and classes created with `new` (entities); on a provider or a module they stay [`NU0001`](./diagnostics#nu0001).

Their **arguments** run when the class is defined, in every file Node loads, so the build checks them there: literals, object and array literals, templates of primitives, functions (not called), module-level values that exist by then, properties of enums, classes, namespace imports and object-literal `const`s, `getSchemaPath()`, `refs()`, `Object.values()`/`Object.keys()`. Anything else, a value declared later or behind a circular import, and the shapes `@nestjs/swagger` throws or warns for (`@ApiTags()` with an object, an `@ApiExtension()` key without `x-`, `@ApiResponse()` options that are not an object literal, a function `enum`) are [`NU0010`](./diagnostics#nu0010).

**The compiler plugin.** With the tsc or webpack builder, `@nestjs/swagger`'s plugin in `nest-cli.json` adds code that runs while classes are defined (each DTO field's initializer as `default`, `require()` of the files that declare enums and response types), which the build does not reproduce: `NU0010` at the plugin entry. With the swc builder the plugin only generates `metadata.ts`, and the build accepts it. Every other plugin is `NU0010` under tsc and webpack too.

**Not yet:** `SwaggerModule.setup()` and `DocumentBuilder` in `main.ts` ([`NU0006`](./diagnostics#nu0006): the OpenAPI document is not served, so `/api` is Nest's 404), mapped types (`PartialType`, ...), `@ApiLink`, `@ApiDefaultGetter`, and reading `swagger/` metadata with `Reflector`.

`difftest/apps/swagger` (29 cases, both modes, `@nestjs/swagger` 12.1.3) decorates controllers, handlers, an entity and DTOs. It also found a difference in `ValidationPipe`, fixed in both backends: `plainToInstance` creates the DTO with every declared field already defined (`useDefineForClassFields`), which a documented-only field makes visible.

## One module per package, in each half

| Half | File | What it knows |
| --- | --- | --- |
| frontend | `frontend/lib/packages/<name>.mjs` | which exports it handles, which versions are supported, how the call's options are read and checked |
| translate | `crates/nest-ultrafast-translate/src/packages/<name>.rs` | what the package means to the program: whole-program checks, what its modules provide and export, the Rust code for what it mounts, creates and subscribes |
| runtime | `crates/nest-ultrafast-runtime/src/packages/<name>/` | what the package does while the app runs |

Each half has a **registry** (`PACKAGES` in `frontend/lib/packages/index.mjs` and in `crates/nest-ultrafast-translate/src/packages/mod.rs`). The core asks the registry and never names a package; the runtime core provides extension points (`middleware::Layer`, container factories, interceptors), not packages.

Options must be literals the build can read: a string, number, boolean, `null` or `undefined`, an array or object literal of them, a `const` holding one, or for a path, `join`/`resolve`/`dirname` over `__dirname`, `import.meta.url` or `process.cwd()`. Each unsupported option is a diagnostic of its own, naming it.

## Adding a package

1. `frontend/lib/packages/<name>.mjs`: export `{ specifier, versions, runtime, help, modules }`, with `versions` the difftested version up to the next major and a spec for each package in `runtime` ([version policy](#version-policy)); read each option and report every one you do not support, naming it. Add it to `PACKAGES`.
2. `crates/nest-ultrafast-translate/src/packages/<name>.rs`: implement `Package`, parse the options into a typed struct with `deny_unknown_fields`, and add it to `PACKAGES`.
3. `crates/nest-ultrafast-runtime/src/packages/<name>/`: the behavior, against the core's extension points; compare its helpers with Node in a `tests/` file where they are ports of npm code.
4. A difftest app that uses every supported option, the corpus app's cases, and the package's row in the diagnostics reference.
