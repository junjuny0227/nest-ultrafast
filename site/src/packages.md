---
title: Packages
description: The official NestJS packages nest-ultrafast supports, their tested version ranges, what is translated, and how a package is added.
---

# Packages

Since M5, official packages are supported one by one, each by a module of its own. Ten are supported today: two of them since M9 (released in 0.2.0), `@nestjs/swagger`'s decorators since M10 (released in 0.4.0), `@nestjs/jwt` and `@nestjs/passport` since M11 (released in 0.5.0), `@nestjs/typeorm` with Postgres since M13 (released in 0.7.0), Prisma 7's `@prisma/client` since M14 (released in 0.8.0), and, on `main` since M15, the Express middleware packages helmet and cookie-parser, which the bootstrap mounts with `app.use()`; that makes twelve. Node's built-in modules are not npm packages: what M12 reproduces of `node:crypto`, `Buffer`, `node:path` and `URL` is listed with the [JavaScript standard library](./compatibility#standard-library).

| Package | Versions | What runs with it (checked) |
| --- | --- | --- |
| `@nestjs/serve-static` | `>=12.1.1 <13.0.0` | `express` `>=5.3.0 <6.0.0` (as the core), `serve-static` `>=2.2.1 <3.0.0`, `send` `>=1.2.1 <2.0.0`, `mime-types` 3.0.2 and `mime-db` 1.54.0 exactly |
| `@nestjs/cache-manager` | `>=12.0.5 <13.0.0` | `cache-manager` `>=7.2.9 <8.0.0`, `keyv` `>=5.6.0 <6.0.0` |
| `@nestjs/event-emitter` | `>=12.0.3 <13.0.0` | `eventemitter2` `>=6.4.9 <7.0.0` |
| `@nestjs/config` | `>=12.1.1 <13.0.0` | `dotenv` `>=18.0.3 <19.0.0`, `es-toolkit` `>=1.53.1 <2.0.0` |
| `@nestjs/observe` | `>=0.3.30 <0.4.0` | nothing it sends: it is reproduced unconnected |
| `@nestjs/swagger` | `>=12.1.3 <13.0.0` | nothing: its decorators only record metadata, which the build leaves out |
| `@nestjs/jwt` | `>=12.0.5 <13.0.0` | `jsonwebtoken` `>=9.0.2 <10.0.0`, `ms` `>=2.1.3 <3.0.0` (jws and jwa float under jsonwebtoken's own ranges) |
| `@nestjs/passport` | `>=12.0.2 <13.0.0` | `passport` `>=0.7.0 <0.8.0`; strategies `passport-jwt` `>=4.0.1 <5.0.0` (`jsonwebtoken` `>=9.0.2 <10.0.0`, `passport-strategy` `>=1.0.0 <2.0.0`) and `passport-local` `>=1.0.0 <2.0.0` (`passport-strategy` `>=1.0.0 <2.0.0`) |
| `@nestjs/typeorm` | `>=12.0.3 <13.0.0` | `typeorm` `>=0.3.31 <0.4.0` or `>=1.1.3 <2.0.0` (the binary follows the installed major where they differ), `pg` `>=8.21.0 <9.0.0` (the binary talks to Postgres itself, as node-pg 8.23.1 does) |
| `@prisma/client` | `7.10.1` exactly | `prisma` and the generated client 7.10.1 exactly (`clientVersion` 7.10.1, engine `d1b3f37`), `@prisma/adapter-pg` 7.10.1 exactly, `pg` `>=8.21.0 <9.0.0` (the binary runs Prisma's query compiler and talks to Postgres itself, as adapter-pg and node-pg do) |
| `helmet` | `>=8.0.0 <9.0.0` | nothing at run time: the build runs the installed helmet with the application's options and the binary replays the headers it sets (M15, on `main`) |
| `cookie-parser` | `>=1.4.7 <2.0.0` | `cookie` `>=0.7.2 <0.8.0`, `cookie-signature` `>=1.0.6 <1.1.0` (ported; M15, on `main`) |

Every other package fails the build with [`NU0005`](./diagnostics#nu0005) where it is used. Prisma 6.x and 5.x, which run another engine than Prisma 7, fail with [`NU0010`](./diagnostics#nu0010) naming the installed version.

## Version policy

**A tested range, up to the next major** (owner decision; since 0.2.1). A package's support is written against, and difftested with, one version. That version is the floor of its range, and the range runs up to, not including, the next major; for a 0.x package, up to the next minor, since semver lets a 0.x minor break. The packages a support runs and reproduces are checked the same way, each resolved where Node loads it, and so is [Nest core](./compatibility#what-the-behavior-is-compared-against) (`>=12.6.2 <13.0.0`). A version below the floor was never compared, and a next major is where breaking changes are announced: both, and any prerelease (`13.0.0-beta.1`), fail the build with [`NU0010`](./diagnostics#nu0010) where the package is used, rather than produce a binary that may answer differently:

```txt
error[NU0010]: @nestjs/serve-static 12.0.0 is installed; nest-ultrafast supports >=12.1.1 <13.0.0
  --> src/app.module.ts:9:5
   = help: nest-ultrafast supports @nestjs/serve-static >=12.1.1 <13.0.0, @nestjs/cache-manager >=12.0.5 <13.0.0, @nestjs/event-emitter >=12.0.3 <13.0.0, @nestjs/observe >=0.3.30 <0.4.0, @nestjs/config >=12.1.1 <13.0.0, @nestjs/swagger >=12.1.3 <13.0.0, @nestjs/jwt >=12.0.5 <13.0.0, @nestjs/passport >=12.0.2 <13.0.0
```

(The test fixture `unsupported-packages` with the installed `@nestjs/serve-static` faked as 12.0.0, at `6ddc6c5`.)

**Newer versions inside a range are difftested every day.** The [drift workflow](./verification#the-drift-workflow) installs the newest version inside every range, with no lockfile, and runs the difftest in both build modes; a release that answers differently turns it red the day it is published. The fix is then support for the new behavior, or a ceiling below that release.

**Two exact pins: `mime-types` 3.0.2 and `mime-db` 1.54.0.** The runtime's Content-Type table is generated from them, and a newer `mime-db` changes the types of extensions no difftest requests, so any other version fails the build (and the drift workflow, the day it is published) instead of answering an old type. Updating means regenerating the table and moving the pin.

**Exact pins for Prisma: `@prisma/client`, `prisma` and `@prisma/adapter-pg` 7.10.1** (since M14). The binary links the query compiler of the one engine the 7.10.1 client ships (`d1b3f37`) and a port of that client's TypeScript, and every Prisma release ships its own engine, so the build checks the generated client's version and engine hash too. A newer 7.x means a new pin.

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

Since 0.4.0 (M10). Its decorators only record OpenAPI metadata (`Reflect.defineMetadata()` under `swagger/` keys, read in its `dist/decorators` source: they register no route, replace no class or method and write no key of Nest, class-validator or class-transformer), so the build accepts them where they are written and leaves them out:

- `@ApiTags`, `@ApiOperation`, `@ApiResponse` and its `@Api*Response` and `@ApiDefaultResponse` shortcuts, `@ApiProperty`, `@ApiPropertyOptional`, `@ApiResponseProperty`, `@ApiHideProperty`, `@ApiParam`, `@ApiQuery`, `@ApiBody`, `@ApiHeader`, `@ApiHeaders`, `@ApiBearerAuth`, `@ApiBasicAuth`, `@ApiCookieAuth`, `@ApiOAuth2`, `@ApiSecurity`, `@ApiExcludeEndpoint`, `@ApiIncludeEndpoint`, `@ApiExcludeController`, `@ApiExtraModels`, `@ApiConsumes`, `@ApiProduces`, `@ApiSchema`, `@ApiExtension`, `@ApiCallbacks`, `@ApiWebhook`, and `getSchemaPath()` and `refs()`;
- on controllers, route handlers, DTOs and classes created with `new` (entities); on a provider or a module they stay [`NU0001`](./diagnostics#nu0001).

Their **arguments** run when the class is defined, in every file Node loads, so the build checks them there: literals, object and array literals, templates of primitives, functions (not called), module-level values that exist by then, properties of enums, classes, namespace imports and object-literal `const`s, `getSchemaPath()`, `refs()`, `Object.values()`/`Object.keys()`. Anything else, a value declared later or behind a circular import, and the shapes `@nestjs/swagger` throws or warns for (`@ApiTags()` with an object, an `@ApiExtension()` key without `x-`, `@ApiResponse()` options that are not an object literal, a function `enum`) are [`NU0010`](./diagnostics#nu0010).

**The compiler plugin.** With the tsc or webpack builder, `@nestjs/swagger`'s plugin in `nest-cli.json` adds code that runs while classes are defined (each DTO field's initializer as `default`, `require()` of the files that declare enums and response types), which the build does not reproduce: `NU0010` at the plugin entry. With the swc builder the plugin only generates `metadata.ts`, and the build accepts it. Every other plugin is `NU0010` under tsc and webpack too.

**Not yet:** `SwaggerModule.setup()` and `DocumentBuilder` in `main.ts` ([`NU0006`](./diagnostics#nu0006): the OpenAPI document is not served, so `/api` is Nest's 404), mapped types (`PartialType`, ...), `@ApiLink`, `@ApiDefaultGetter`, and reading `swagger/` metadata with `Reflector`.

**Since 0.5.0 (M11)** the argument check follows literal values further, as Node evaluates them when the class is defined: a property read through an object literal's shorthand (`EXAMPLES = { INDUSTRY }`, also through imports and `export *` barrels) or through spreads of object literals, an array literal's element at a literal index, `source` and `flags` of a regular expression `const`, `+` of strings, numbers and booleans, and spreads of array-literal `const`s (`enum: [...ROLES]`). The spreads assume that the built-in array iterator is not replaced and that the `const` array is not changed after it is defined. Their neighbours stay [`NU0010`](./diagnostics#nu0010) with a precise message (an object or `bigint` operand of `+`, a spread of a `Set` or a string, other properties of a regular expression, an index after a spread or at a hole).

`difftest/apps/swagger` (35 cases, both modes, `@nestjs/swagger` 12.1.3) decorates controllers, handlers, an entity and DTOs, since M11 with every argument shape above. It also found a difference in `ValidationPipe`, fixed in both backends: `plainToInstance` creates the DTO with every declared field already defined (`useDefineForClassFields`), which a documented-only field makes visible.

## @nestjs/jwt

Since 0.5.0 (M11). `JwtService` is a thin layer over jsonwebtoken, so the runtime ports jsonwebtoken 9 with HMAC secrets (HS256, HS384, HS512) in its order of checks, with its error messages, its claim order and `ms` for `expiresIn` strings; `crates/nest-ultrafast-runtime/tests/jwt.rs` compares the port with jsonwebtoken in Node (68 sign cases, 8,568 verify combinations, decode, 710 `ms` strings). jsonwebtoken 9.0.2, which passport-jwt installs in some apps, is in the range and was difftested with `drift.mjs --pin jsonwebtoken@9.0.2`.

- `JwtModule.register(options)`, `JwtModule.registerAsync({ imports, inject, useFactory, global })`, with a factory that reads `process.env` or calls the methods of the class instances it injects (`inject: [ConfigService]`, `(config: ConfigService) => ({ secret: config.get('JWT_SECRET') })`), `JwtModule` imported by itself, and `exports: [JwtModule]`;
- `sign`, `signAsync`, `verify`, `verifyAsync` and `decode` of an injected `JwtService`, with the module's and the call's options (`expiresIn`, `notBefore`, `audience`, `issuer`, `subject`, `jwtid`, `keyid`, `algorithm`, `header`; `algorithms`, `maxAge`, `clockTolerance`, `ignoreExpiration`, `complete`, ...) and a secret per call;
- `instanceof JsonWebTokenError`, `TokenExpiredError` and `NotBeforeError` on a caught error, whose `message` and `name` read exactly.

**Not yet:** RSA, EC and PS keys: an asymmetric algorithm with a string secret gives jsonwebtoken's own error, but a PEM or `KeyObject` secret, `secretOrKeyProvider` and the deprecated `secretOrPrivateKey` are refused at run time with a logged 500 ([known differences](./compatibility#behavior-that-is-not-reproduced)), and `useClass`, `useExisting` and `extraProviders` in `registerAsync()` are [`NU0010`](./diagnostics#nu0010).

`difftest/apps/jwt` (65 cases, both modes) compares tokens by verifying them, not by masking them: see [Verification](./verification#json-web-tokens).

## @nestjs/passport

Since 0.5.0 (M11), with passport 0.7, passport-jwt 4 and passport-local 1. A strategy or a guard is a class of the application that extends a mixin of the package, and the build reads it as one: the constructor's code before `super(...)` runs as written, `super(options)` registers the strategy, and the guard gets passport's `authenticate` and the default `handleRequest` unless it overrides them.

- `PassportModule` imported by itself and `PassportModule.register({ defaultStrategy, session, property: 'user' })`;
- strategies `class X extends PassportStrategy(Strategy, name?)` of passport-jwt, with `jwtFromRequest` one of `ExtractJwt.fromAuthHeaderAsBearerToken()`, `fromAuthHeaderWithScheme()`, `fromHeader()`, `fromUrlQueryParameter()`, `fromBodyField()` or `fromExtractors([...])` of them, an HMAC `secretOrKey` (also from `ConfigService`), `ignoreExpiration`, `issuer`, `audience`, `algorithms` and `passReqToCallback`, and of passport-local, with `usernameField`, `passwordField` and `passReqToCallback`; their `validate()`, sync or async, returning a user, a falsy value or `[user, info]`, or throwing;
- `@UseGuards(AuthGuard('jwt'))`, and classes that extend `AuthGuard('jwt')`: empty, with `canActivate` (calling `super.canActivate(context)`, the `@Public()` pattern with `Reflector`) and with `handleRequest(err, user, info)` (testing and rethrowing `err`, `instanceof TokenExpiredError`, `super.handleRequest(...)`);
- `req.user` and `req.authInfo`, Nest's 401 bodies, passport-local's missing credentials as 401, an unknown strategy as Node's 500, and passport-jwt's constructor errors failing the start with status 1 as in Nest.

**Not yet:** other strategies (OAuth, API keys, passport-anonymous), `AuthGuard()` without a name, `AuthGuard([...])` with several strategies, `PassportModule.registerAsync()`, a `property` other than `'user'`, an application function as `jwtFromRequest`, replacing `getRequest()`, `getResponse()` or `getAuthenticateOptions()`, and reading `handleRequest`'s `context` ([`NU0010`](./diagnostics#nu0010), [`NU0007`](./diagnostics#nu0007), [`NU0004`](./diagnostics#nu0004)). passport's own `session` strategy is refused at run time.

`difftest/apps/passport` (121 cases, both modes) and two `difftest/startup.mjs` scenarios check it.

## @nestjs/typeorm

Since 0.7.0 (M13), with the postgres driver only. TypeORM runs on node-pg, so the runtime has a Postgres client that sends what node-pg 8 sends and reads values as its type parsers do, and builds TypeORM's statements as TypeORM 1.1.3 or 0.3.31 builds them, whichever the app installs. The difftest compares the responses, every statement each side sent to Postgres and the tables' contents afterwards ([how](./verification#a-database)).

```ts [difftest/apps/orm-typeorm-read/src/app.module.ts]
@Module({
  imports: [
    ConfigModule.forRoot(),
    TypeOrmModule.forRootAsync({
      imports: [ConfigModule],
      inject: [ConfigService],
      useFactory: (config: ConfigService) => ({
        type: 'postgres',
        url: config.getOrThrow<string>('DATABASE_URL'),
        entities: [Author, Book, BookTag],
        synchronize: false,
      }),
    }),
    TypeOrmModule.forFeature([Author, Book, BookTag]),
    LibraryModule,
  ],
  controllers: [AuthorsController, BooksController, EdgeController],
})
export class AppModule {}
```

- `TypeOrmModule.forRoot(options)` and `forRootAsync({ imports, inject, useFactory })`, once, with `type: 'postgres'`, `url` (no query parameters) or `host`, `port`, `username`, `password`, `database` (node-pg's defaults and `PG*` variables fill what is missing), `entities: [...]`, `migrationsRun` with `migrations` of migration classes or `join(__dirname, '<glob>')`, `synchronize`, `logging` and `autoLoadEntities` `false`, `retryAttempts`/`retryDelay`;
- `DataSource` injected by type or with `@InjectDataSource()`, and `dataSource.query(sql, parameters)`;
- entity classes: `@Entity`, `@Column` (integer, numeric, floating-point, text, uuid, boolean, date, timestamp and JSON types), `@PrimaryColumn`, `@PrimaryGeneratedColumn` (`increment`, `uuid`), `@CreateDateColumn`, `@UpdateDateColumn`, `@ManyToOne`/`@OneToMany`/`@OneToOne` with `@JoinColumn`, and `@Index`/`@Unique`/`@Check` as metadata;
- `TypeOrmModule.forFeature([...])` and `@InjectRepository(Entity)`, with `find`, `findBy`, `findOne`, `findOneBy`, `findOneOrFail`, `findOneByOrFail`, `count`, `countBy`, `exists`, `existsBy` (`select`, `where` with `In`, `Not`, `IsNull`, `LessThan`, `LessThanOrEqual`, `MoreThan`, `MoreThanOrEqual`, `Like`, `ILike`, `Between`, `Equal`, `And`, `Or`, `order`, `skip`, `take`), and `create`, `merge`, `save`, `insert`, `update`, `delete`;
- `createQueryBuilder(alias?)` with `select`/`addSelect`, `where`/`andWhere`/`orWhere` with strings and `:name`/`:...list` parameters, `setParameter(s)`, `innerJoin`/`leftJoin` of the main alias's relations, `orderBy`/`addOrderBy`, `skip`/`take`/`limit`/`offset`, `getMany`, `getOne`, `getCount`, `getManyAndCount`, `getRawMany`, `getRawOne`, and `insert().values().orIgnore()`, `update().set().where()`, `delete().where()` with `execute()`;
- `QueryFailedError`, `EntityNotFoundError` and TypeORM's other errors, read exactly (`message`, `name`), not printed.

**Not yet:** other drivers (MySQL, sql.js, ...), TLS (`ssl`), `synchronize` and `logging` other than `false`, named data sources, `relations` and `leftJoinAndSelect` (entities of joined relations), cascades, eager and lazy relations, `@ManyToMany`, `@DeleteDateColumn`, column `transformer`s, `upsert`, `softDelete`, `remove`, `transaction()`, `DataSource.getRepository()` ([`NU0010`](./diagnostics#nu0010) at build, or a logged 500 when called: [what is supported](./compatibility#typeorm)).

Six difftest apps check it in both modes: `orm-typeorm-basic` (27 checks), `-root` (7), `-read` (49), `-write` (39), `-migrate` (6) and `-qb` (50), each count with its statement log and table dump; typeorm 0.3.31 and pg 8.21.0 were checked in pair runs outside the repository.

## @prisma/client {#prisma-client}

Since 0.8.0 (M14): Prisma 7.10.1 with the prisma-client-js generator, on Postgres through `@prisma/adapter-pg`. The binary compiles each query with Prisma's own query compiler, the Rust crate the generated client ships as WebAssembly, linked into the engine at the client's engine hash, and runs the plan as the client and adapter-pg run it, on the runtime's node-pg client. The difftest compares the responses, every statement each side sent and the tables afterwards ([how](./verification#a-database)). Building nest-ultrafast from source takes Rust 1.89 since then.

```ts [difftest/apps/orm-prisma-read/src/prisma.service.ts]
@Injectable()
export class PrismaService extends PrismaClient implements OnModuleInit, OnModuleDestroy {
  constructor(config: ConfigService) {
    const connectionString = config.getOrThrow<string>('DATABASE_URL');
    super({
      adapter: new PrismaPg({ connectionString, max: 4 }),
    });
  }

  async onModuleInit() {
    await this.$connect();
  }

  async onModuleDestroy() {
    await this.$disconnect();
  }
}
```

- a class of the application that extends `PrismaClient` with `super({ adapter: new PrismaPg(options) })` (a connection string, or `connectionString`, `host`, `port`, `user`, `password`, `database` and `max`), one instance, `$connect()` and `$disconnect()`;
- `await` of a model's action, or a query returned by an async function: `findUnique`, `findUniqueOrThrow`, `findFirst`, `findFirstOrThrow`, `findMany`, `count`, `aggregate`, `groupBy`, `create`, `createMany`, `createManyAndReturn`, `update`, `updateMany`, `updateManyAndReturn`, `upsert`, `delete`, `deleteMany`, with `where` (scalar and relation filters), `select`, `include`, `omit`, `orderBy`, `cursor`, `distinct`, `take`, `skip`, nested writes and `increment`/`decrement`/`multiply`/`divide`; the client's value generators `now()`, `@updatedAt`, `uuid()`, `cuid()`; Decimal and Bytes values;
- `e instanceof Prisma.PrismaClientKnownRequestError` with `e.code`, `e.meta`, `e.clientVersion` and `e.name`;
- raw SQL: `$queryRaw` and `$executeRaw` as tags or of a `Prisma.sql` value, `$queryRawUnsafe`, `$executeRawUnsafe`, `Prisma.sql`, `Prisma.join`, `Prisma.raw`;
- interactive transactions: `$transaction(async (tx) => ..., { isolationLevel, maxWait, timeout })`, the callback an arrow function written there, with `tx` passed on to other methods typed `Prisma.TransactionClient`.

**Not yet:** the `prisma-client` (TypeScript) generator, other `PrismaClient` options and adapters, a `PrismaClient` used directly, `$extends` and the other `$` methods, `$transaction([...])`, a nested `tx.$transaction()`, a query inside `Promise.all([...])` or not awaited, BigInt results, reading or printing a Prisma error's message, and Prisma 6 and older ([`NU0010`](./diagnostics#nu0010) at build, or a logged 500 when called: [what is supported](./compatibility#prisma)).

Four difftest apps check it in both modes: `orm-prisma-read` (36 checks), `-relations` (62), `-write` (56) and `-tx` (27), each count with its statement log and table dump.

## helmet

On `main` since M15, with helmet 8. `app.use(helmet(options))` and `app.use(path, helmet(options))`, where the options are known when the application is built (literals and `const`s of them). helmet's middleware is then a pure function of its options: it sets and removes the same headers on every request. So the build runs the helmet the application installed, with those options, against a stand-in response that records each `setHeader` and `removeHeader` call (and a request that flags any read, which would make the result depend on the request), and the binary makes the same changes on every request that reaches the mount, before the routes, Nest's 404 and error replies, static files and CORS preflights. This follows the installed release exactly, without a port to keep in step with it.

**Not yet:** options computed at startup, options with functions (a CSP directive computed per request), options that make helmet throw (its message is quoted in the diagnostic), helmet's single middlewares (`helmet.frameguard()`, ...), and helmet 9 ([`NU0006`](./diagnostics#nu0006), [`NU0010`](./diagnostics#nu0010)).

`difftest/apps/middleware` checks helmet's defaults and helmet with options, on a route and a 404, under a case-insensitive mount, in both modes.

## cookie-parser

On `main` since M15, with cookie-parser 1.4 over cookie 0.7 and cookie-signature 1.0. `app.use(cookieParser(secret))`, also under a path, with a string, a list of strings or no secret, computed at startup too. The result depends on each request's `Cookie` header, so the runtime ports it: `req.cookies` (cookie's `parse`: spaces, quotes, percent-decoding, a bad escape kept, the first of duplicates, `__proto__` skipped), `req.signedCookies` (HMAC-SHA256 `s:` values with the secrets in order, `false` when tampered), JSON cookies (`j:`) and `req.secret`. `crates/nest-ultrafast-runtime/tests/cookie_parser.rs` compares the port with cookie-parser in Node on 4,000 generated headers with both secret forms.

**Not yet:** `cookieParser(secret, options)` (cookie's `decode`; [`NU0006`](./diagnostics#nu0006)) and signing a cookie with `res.cookie(name, value, { signed: true })`.

`difftest/apps/middleware` checks plain, quoted, badly escaped, duplicate, integer-key, `__proto__`, `j:`, signed, tampered, other-secret and non-ASCII cookies in both modes.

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
