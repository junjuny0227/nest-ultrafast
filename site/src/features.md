---
title: Supported features
description: Everything nest-ultrafast translates, by topic - the application shape, request input, handler code, async code, pipes, guards and interceptors, the bootstrap, logging, configuration, the standard library, databases, authentication, file uploads, Swagger, scheduled jobs and rate limiting, and the package layer - with the release that brought each.
---

# Supported features

Everything below is checked against real Nest by the [differential test](./verification) or the [corpus](./verification#the-corpus). Anything not listed fails the build with a located diagnostic ([Diagnostics](./diagnostics)). The [Overview](./overview/controllers) pages explain each Nest building block, and [Packages](./packages) each supported package with its versions.

Each item ends with the release that brought it: <span class="nu-since">since 0.1.0 (M1)</span> means released in 0.1.0 by milestone M1. [By release](#milestone-by-milestone) lists the milestones in order.

**On this page:** [By area](#by-area) · [Application shape and modules](#application-shape) · [Routes and request input](#request-input) · [Handler code: the JavaScript subset](#handler-code) · [Async code](#async-code) · [Pipes, guards and interceptors](#pipes-guards-interceptors) · [The bootstrap: `main.ts` and Express](#bootstrap) · [Logging](#logging) · [Configuration and the environment](#configuration) · [The JavaScript standard library](#standard-library) · [Databases](#databases) · [Authentication](#authentication) · [File uploads](#file-uploads) · [OpenAPI: `@nestjs/swagger`](#swagger) · [Scheduled jobs and rate limiting](#scheduling-and-rate-limiting) · [Packages and versions](#packages-and-versions) · [By release](#milestone-by-milestone)

## By area {#by-area}

| Area | Supported |
|---|---|
| Application shape | `@Module` with `imports`/`exports`/`providers`/`controllers`, re-exports, `@Global()`; `@Controller`, `@Get`/`@Post`/`@Put`/`@Patch`/`@Delete`; `NestFactory.create(AppModule, options?)` + `app.listen(port, host?)`; the default app of `nest new` as it is scaffolded |
| Request input | `@Param`, `@Query`, `@Body`, `@Headers`; Express 5 query and body parsing; `ParseIntPipe`, `ParseFloatPipe`, `ParseBoolPipe`; `@HttpCode`, `@Header`. Since 0.4.0 (M10): custom parameter decorators (`createParamDecorator()`), `ParseUUIDPipe` and parse-pipe options, `@Req()` and `@Res()` with Express 5's responses. Since 0.9.0 (M15): `@Ip()` and `req.ip`/`ips`/`protocol`/`secure`/`hostname` under the application's `trust proxy`. Since 0.10.0 (M16): the request destructured (`const { method, url } = request`) or passed to an application method typed with Express's `Request`, and `response.statusCode` of `getResponse()` |
| Handler logic | A JavaScript subset with JavaScript's semantics, `HttpException` and its built-in subclasses, `console.log` and friends, `process.env.NAME`. Since 0.4.0 (M10): `?.`, destructuring, parameter defaults, spreads, loops and `switch`, `typeof`/`instanceof`; `try`/`catch`/`finally` and `throw new Error()`; module-level `const`s, enums and functions; `Logger` fields of providers and controllers. Since 0.5.0 (M11): a caught error's `message`, `name`, `String(e)` and printing it with `Logger` or `console`, exact or refused at run time. Since 0.10.0 (M16): `array[index]` reads and writes, `res.send(buffer)` |
| Classes (M10, since 0.4.0) | Constructor bodies, getters, static fields and methods, inheritance between the application's classes |
| DI | `@Injectable()`, constructor and `@Inject()` property injection, `@Optional()`, `useValue`/`useFactory`/`useClass`/`useExisting` under class, string and symbol tokens, the app's own dynamic modules; `onModuleInit`, `onApplicationBootstrap` and the shutdown hooks. Since 0.5.0 (M11): factories that call methods of the class instances they inject (`(config: ConfigService) => ...`). Since 0.10.0 (M16): `providers: [Logger]` and an injected `Logger`, a class that extends `ConfigService` |
| Async | `async`/`await`, `Promise.resolve()`, `Promise.all()`, `setTimeout` inside `new Promise`, V8's microtask order; since 0.6.0 (M12), `Promise.allSettled()` and `Promise.race()` |
| Pipeline | Pipe classes, `ValidationPipe` with class-validator DTOs, guards with `Reflector`, interceptors with RxJS `map`/`tap`, at global, class, method and parameter level, in Nest's order |
| Bootstrap | `useGlobalPipes/Guards/Interceptors`, `APP_PIPE`/`APP_GUARD`/`APP_INTERCEPTOR`, `setGlobalPrefix(prefix, { exclude })`, `enableShutdownHooks()`, `module.hot`; `NestFactory.create()` options `instrument` (`@nestjs/observe`) and Nest's defaults (`bodyParser: true`, ...). Since 0.3.0: `enableCors()` and the `cors` option, the port and host from `process.env` or `ConfigService`, `app.get()` of `ConfigService` or a provider, Nest's `Logger` with the `logger` option, `bufferLogs` and `useLogger()`, `bootstrap().catch()` that ends in `process.exit()`, a bootstrap that is a `const` arrow function or imported, `const`s in the entry file (the list is [below](#bootstrap)). Since 0.9.0 (M15): the bootstrap as application code, `app` a value that helpers take and return, branches, `try`, `createApp()`, the listen callback, CORS options computed at startup; Express settings, body parsers, `rawBody`, `useStaticAssets()`; the application's own LoggerService; `app.use()` middleware, helmet and cookie-parser. Since 0.10.0 (M16): Nest's ExceptionsZone for a start that fails, with `abortOnError` `true` or `false` |
| Serialization | `ClassSerializerInterceptor` with `@Exclude()`, `@Expose()`, `@Transform()`; `randomUUID()` of `node:crypto` |
| OpenAPI (M10, since 0.4.0) | The decorators of `@nestjs/swagger` (metadata only). Since 0.5.0 (M11): arguments that read literal values through shorthand properties, spreads, array elements and `+`. Since 0.10.0 (M16): `DocumentBuilder`, `createDocument()` and `SwaggerModule.setup()` with arguments known when the application is built, and the compiler plugin under the tsc builder; the document, Swagger UI and its files are computed at build and served as Nest serves them |
| File uploads (M16, since 0.10.0) | `FileInterceptor`, `FilesInterceptor`, `FileFieldsInterceptor`, `AnyFilesInterceptor` and `NoFilesInterceptor` with literal `limits` (multer's memory storage), `@UploadedFile()`/`@UploadedFiles()`, `MulterModule.register()` and `registerAsync()`, `ParseFilePipe` with `MaxFileSizeValidator` and `FileTypeValidator` (`skipMagicNumbersValidation: true`; since 0.11.0 (M16b), also the type file-type 22.3.0 detects from the file's bytes, ported); multer 2.5, busboy 1.6 and append-field ported |
| Authentication (M11, since 0.5.0) | `@nestjs/jwt` (`JwtModule`, `JwtService`, HMAC secrets); `@nestjs/passport` with passport-jwt and passport-local strategies, `AuthGuard('name')` and the guards that extend it (`canActivate` with `super.canActivate()`, `handleRequest`), `req.user` |
| JavaScript standard library (M12, since 0.6.0) | String, number and `Math` methods; `Date` (local time only in a UTC zone); `Map`, `Set`, their iterators and live iteration, `Array.from`; array methods with callbacks and V8's sort; `Object.keys`/`values`/`entries`/`fromEntries`/`hasOwn`; `JSON.parse`, `JSON.stringify` with a replacer and an indent; Node's `createHash`/`createHmac`, `randomBytes`, `Buffer`, `node:path`, `URL`, `URLSearchParams`. Matched by the callee's declaration; the rest is a located diagnostic |
| Scheduled jobs (M17, since 0.12.0) | `@nestjs/schedule`: `ScheduleModule.forRoot()`, `@Cron()` with time zones and UTC offsets (cron 4.4.0's parser and DST rules, the IANA database of Node's ICU), `@Interval()`, `@Timeout()`, their errors logged as Nest logs them, `SchedulerRegistry` on the jobs the decorators declare, and the jobs stopped at shutdown |
| Rate limiting (M17, since 0.12.0) | `@nestjs/throttler`: `ThrottlerModule.forRoot()`/`forRootAsync()`, named throttlers, `ThrottlerGuard` global, per route and extended with overrides, `@Throttle()`/`@SkipThrottle()`, the 429 with Nest's body, `Retry-After` and `X-RateLimit-*` headers, the in-memory storage |
| Databases (M13, since 0.7.0) | Postgres through `@nestjs/typeorm`: `TypeOrmModule.forRoot`/`forRootAsync` with the postgres driver, `DataSource.query()`, entities and their relations as metadata, `forFeature` and `@InjectRepository`, the find methods with their operators, `create`/`merge`/`save`/`insert`/`update`/`delete`, query builders with joins and paging, `migrationsRun`; typeorm 0.3.x and 1.x. Since 0.8.0 (M14): Prisma 7.10.1 on Postgres through `@prisma/adapter-pg`: a class that extends `PrismaClient`, model reads with relations and aggregates, writes with nested writes, raw SQL, `PrismaClientKnownRequestError`, interactive transactions (`$transaction(async (tx) => ...)`); Prisma 6 and older refused by version |

## Application shape and modules {#application-shape}

### Controllers and routes {#controllers-and-routes}

- Controllers registered in a root module (`@Module({ controllers: [...] })`). <span class="nu-since">since 0.1.0 (M0)</span>
- Route handlers with `@Get`, `@Post`, `@Put`, `@Patch` and `@Delete`. Sync and `async` handlers both work. <span class="nu-since">since 0.1.0 (M0)</span>
- Route parameters as whole path segments (`@Get(':id')`, `@Controller('users/:userId')`), percent-decoded like Express. <span class="nu-since">since 0.1.0 (M1)</span>

### Providers, modules and dependency injection {#dependency-injection}

- `@Injectable()` class providers and constructor injection by type (the token TypeScript writes into `design:paramtypes`), into controllers and providers. <span class="nu-since">since 0.1.0 (M2)</span>
- Several modules with `imports` and `exports`, re-exported modules, and Nest's visibility rules. Singletons, one instance per declaring module. <span class="nu-since">since 0.1.0 (M2)</span>
- `onModuleInit` and `onApplicationBootstrap`, in Nest's order. <span class="nu-since">since 0.1.0 (M2)</span>
- The resolution runs in a runtime container (`di.rs`); the build runs the same container on the app's graph, so wiring that Nest rejects at startup (missing provider, not exported, provider or module cycle, unknown export, ...) fails the build with `NU0009` and Nest's own message, at its source. <span class="nu-since">since 0.1.0 (M2)</span>
- Still no scopes, `forwardRef` or exception filters; using any of them is a build error with a located `NUxxxx` code. <span class="nu-since">since 0.1.0 (M2)</span>

### Custom providers, tokens and dynamic modules {#custom-providers}

- Custom providers `{ provide, useValue }`, `{ provide, useFactory, inject }` (sync and `async` factories, `{ token, optional: true }`), `{ provide, useClass }` and `{ provide, useExisting }`, under class, string and symbol tokens; exports by token. <span class="nu-since">since 0.1.0 (M4)</span>
- `@Inject(token)` on constructor parameters and on properties, and `@Optional()`. <span class="nu-since">since 0.1.0 (M4)</span>
- Dynamic modules of the application: a static method such as `register(options)` that returns `{ module, imports, providers, controllers, exports, global }`. Every call is a module of its own, with its own arguments, as in Nest; `@Global()` and `global: true` modules are visible everywhere and initialize first. <span class="nu-since">since 0.1.0 (M4)</span>
- `useClass` of another class than the parameter's type is called through the token: the build sees from the resolved graph which dependencies are not always their type's class and calls their methods by name on whatever instance the container made. See [docs/architecture.md](https://github.com/junjuny0227/nest-ultrafast/blob/main/docs/architecture.md#how-a-class-holds-a-dependency-static-dynamic-value). <span class="nu-since">since 0.1.0 (M4)</span>
- Wiring Nest rejects with these tokens (an unknown or unexported token, a factory's or alias's missing dependency, an unknown property dependency, an unknown exported token) fails the build with Nest's message, word for word. <span class="nu-since">since 0.1.0 (M4)</span>
- **Factories that take class instances**: a `useFactory` with `inject: [ConfigService]` (or an application provider) calls the instance's methods, `config.get('JWT_SECRET')`, in `JwtModule.registerAsync()` and in the application's own custom providers. <span class="nu-since">since 0.5.0 (M11)</span>
- Dynamic modules of packages other than the supported ones (`TypeOrmModule.forRoot()`, `JwtModule.register()`, ...), `forwardRef()`, `ConfigurableModuleBuilder`, async dynamic modules of the application, and a value injected where the code calls methods (`useValue: mockService` for a class type) fail the build with a located `NU0005`. <span class="nu-since">since 0.1.0 (M4)</span>

### Module scope and classes {#module-scope-and-classes}

- **Module scope and class shape** (`module-scope`): module-level `const`s evaluated once at startup in Node's load order, `enum`s, `@nestjs/common` enums, top-level functions; constructor bodies in Nest's instantiation order, getters, static fields and methods, inheritance between the application's classes with `super(...)` and `super.method()`. <span class="nu-since">since 0.4.0 (M10)</span>

## Routes and request input {#request-input}

### Parameters, parse pipes and response metadata {#parameters}

- `@Param()`, `@Query()`, `@Body()` and `@Headers()`, with or without a property name. The query string is parsed like Express 5 (`querystring`), the body like Nest's default JSON and urlencoded parsers, including Nest's 400 for malformed JSON. <span class="nu-since">since 0.1.0 (M1)</span>
- `ParseIntPipe`, `ParseFloatPipe` and `ParseBoolPipe` (as a class or `new X()`), with Nest's 400 bodies. <span class="nu-since">since 0.1.0 (M1)</span>
- `@HttpCode(n)` (a number or an `HttpStatus` member) and `@Header(name, value)`. <span class="nu-since">since 0.1.0 (M1)</span>
- **Route parameters** (`params-custom`): decorators of the application made with `createParamDecorator((data, ctx) => ...)`, run per request after the guards and interceptors, with pipes (`ValidationPipe` with `validateCustomDecorators`); `ParseUUIDPipe` (versions 1 to 8 and `all`), and the parse pipes' `errorHttpStatusCode` and `optional` options ([NU0003](./diagnostics#nu0003)). <span class="nu-since">since 0.4.0 (M10)</span>

### `@Req()` and `@Res()` {#req-and-res}

- **`@Req()` and `@Res()`** (`req-res`): the request object guards get, with `path` and `get(name)`; the response's `status`, headers, `type`, `cookie`/`clearCookie`, and, when the handler owns the response, `json`, `send`, `end`, `redirect` and `sendStatus` with Express 5's `ETag`, freshness, `HEAD` and content negotiation. <span class="nu-since">since 0.4.0 (M10)</span>

## Handler code: the JavaScript subset {#handler-code}

### Statements and expressions {#statements-and-expressions}

- Handler bodies in a defined JavaScript subset: `const`, `if`/`else`, `return`, `throw new NotFoundException(...)` (and `HttpException` and its other built-in subclasses), literals, template literals, property reads, `+`, `===`, `!==`, `&&`, `||`, `??`, `!`, `?:`, `String()`, `Number()` and `JSON.stringify()`. They compile to Rust over a runtime value type that keeps JavaScript's semantics. <span class="nu-since">since 0.1.0 (M1)</span>
- Stateful services: class fields with initializers, `this.field` reads and writes, `this.method()`, `this.provider.method()`, `let`, assignment, `++`/`--`, arithmetic and comparisons, object spread, `push`, and `find`/`findIndex`/`filter`/`map` with arrow functions. Arrays and objects are shared by reference as in JavaScript, and a lock keeps Node's guarantee that two requests' code never interleaves. <span class="nu-since">since 0.1.0 (M2)</span>
- **Everyday syntax** (`syntax`): optional chaining, destructuring in declarations, `for...of` and parameters, parameter defaults (route handlers too), array spreads, `for`/`while`/`do...while`/`for...of`, `switch`, `typeof`, `instanceof`, `== null`, with V8's semantics. <span class="nu-since">since 0.4.0 (M10)</span>

### Errors {#errors}

- **Errors** (`exceptions`): `try`/`catch`/`finally` with JavaScript's completion rules across `await`, `throw new Error(message)` (and the six other standard error classes) answered as Nest answers it, and a caught error thrown again, tested with `instanceof`, and read where TypeScript knows it is an `HttpException`. <span class="nu-since">since 0.4.0 (M10)</span>
- **Caught errors** (`caught-errors`): `e.message`, `e.name`, `String(e)`, `` `${e}` ``, `e?.message`, and `this.logger.error('failed', e)`, `logger.error(msg, e.stack)`, `console.error(e)`: Node's text where the binary knows it (the application's errors, `HttpException`s, jsonwebtoken's and passport's), a 500 with a log line where V8 wrote it; printed as `util.inspect` prints them, without V8's stack frames. Of the 186 `catch` clauses in the 7 module-reaching corpus apps, 129 (69%) now use the caught error only in supported ways, up from 56 (30%) (static TypeScript scan at `37af86c`). <span class="nu-since">since 0.5.0 (M11)</span>
- **`payload.sub`** and other names that a built-in prototype also has, read on a value typed `any`: the property of a plain object, as in V8, or a 500 with a log line where V8 would answer the inherited function. <span class="nu-since">since 0.5.0 (M11)</span>

### e-invoice-eu's forms {#e-invoice-eu-forms}

- **e-invoice-eu's own forms** (`einvoice-nest`, `sample-19-auth-jwt`): the request destructured or passed to an application method, `response.statusCode` in an interceptor, `array[i] = value`, `providers: [Logger]` and an injected `Logger`, a class that extends `ConfigService`, several `ConfigModule.forRoot()` with the same env options, `res.send(buffer)`. Library code is now named in its diagnostic (`` `x()` is code of the package js-yaml: calling it is not supported ``). <span class="nu-since">since 0.10.0 (M16)</span>

## Async code {#async-code}

### Promises and `await` {#promises-and-await}

- `async` handlers, service methods and lifecycle hooks, `await`, returned promises (Nest awaits a handler's result), `Promise.resolve()` and `Promise.all()` over an array or `array.map(...)`. Promises run on a microtask queue with V8's job order, so async calls that interleave at their `await`s (and lose updates, or not) do so as in Node. A rejection, before or after an `await`, becomes Nest's exception reply. <span class="nu-since">since 0.1.0 (M3a)</span>
- The realm lock covers a request's whole run, every `await` included, as Node's event loop does for code that waits for no I/O: requests on different connections never interleave. See [docs/architecture.md](https://github.com/junjuny0227/nest-ultrafast/blob/main/docs/architecture.md#the-realm-lock-and-await). <span class="nu-since">since 0.1.0 (M3a)</span>
- In the core: `await new Promise(resolve => setTimeout(resolve, ms))`, a real timer during which other requests run, as on Node's event loop. <span class="nu-since">since 0.1.0 (M5)</span>
- A promise must be awaited, returned or passed to `Promise.all`/`Promise.resolve`; `.then()`, `new Promise()` (other than the timer form of M5), `Promise.race()` and friends, async callbacks and `for await` fail the build with `NU0004`. (Since 0.6.0, M12, `Promise.allSettled()` and `Promise.race()` are supported: see [the standard library](#standard-library).) <span class="nu-since">since 0.1.0 (M3a)</span>

## Pipes, guards and interceptors {#pipes-guards-interceptors}

### Pipes and `ValidationPipe` {#pipes}

- Pipe classes of the application (`PipeTransform`, sync or async, with dependencies), `@UsePipes` on controllers and handlers, pipes on parameters, `app.useGlobalPipes()` and `APP_PIPE`, applied in Nest's order (global, class, method, parameter) and with Nest's `ArgumentMetadata` (`type`, `data`, `metatype`). <span class="nu-since">since 0.1.0 (M3b)</span>
- `ValidationPipe` with class-validator DTOs: `IsString`, `IsInt`, `IsNumber`, `IsBoolean`, `IsNotEmpty`, `IsOptional`, `Min`, `Max` and `Length`, and the options `whitelist`, `forbidNonWhitelisted`, `transform`, `disableErrorMessages`, `forbidUnknownValues`, `skipMissingProperties` and `stopAtFirstError`. The 400 bodies match Nest's, message order included. <span class="nu-since">since 0.1.0 (M3b)</span>

### Guards {#guards}

- Guards (`CanActivate`, sync or async) with `@UseGuards` on controllers and handlers, `app.useGlobalGuards()` and `APP_GUARD`; `context.switchToHttp().getRequest()` (read and write its properties, e.g. `request.user`); `Reflector` `get`, `getAllAndOverride` and `getAllAndMerge` over `SetMetadata`, `Reflector.createDecorator()` and decorator helpers such as the sample's `@Roles`; Nest's 403 `Forbidden resource`. <span class="nu-since">since 0.1.0 (M3b)</span>

### Interceptors {#interceptors}

- Interceptors (`NestInterceptor`, `intercept()` sync or async) at every level, returning `next.handle()` with the RxJS operators `map` and `tap`, and `Date.now()` for timing. The order is Nest's: guards, interceptors before `next.handle()`, pipes, the handler, interceptors after it (innermost first). See [docs/architecture.md](https://github.com/junjuny0227/nest-ultrafast/blob/main/docs/architecture.md#guards-interceptors-and-pipes). <span class="nu-since">since 0.1.0 (M3b)</span>
- Other RxJS operators (`catchError`, `timeout`, ...), `ExecutionContext` methods other than the ones above, other class-validator decorators and validation options fail the build with a located diagnostic. <span class="nu-since">since 0.1.0 (M3b)</span>

### Serialization {#serialization}

- `ClassSerializerInterceptor` over the application's entities with class-transformer's `@Exclude()`, `@Expose()` (fields and getters) and `@Transform()`; `new` of the application's own classes, `Object.assign()`, and `randomUUID()` of `node:crypto`. <span class="nu-since">since 0.1.0 (M4 quick wins)</span>

## The bootstrap: `main.ts` and Express {#bootstrap}

### `NestFactory.create()` and its options {#create-options}

- A bootstrap of `NestFactory.create(AppModule)` plus `app.listen(port)`, where the port is a number or `process.env.NAME ?? number` (or `||`). <span class="nu-since">since 0.1.0 (M0)</span>
- `NestFactory.create(AppModule, options)` is read option by option: `instrument`, and Nest's options given with Nest's default value (`abortOnError: true`, `autoFlushLogs: true`, `bodyParser: true`, `bufferLogs: false`, `cors: false`, `forceCloseConnections: false`, `preview: false`, `rawBody: false`, `return503OnClosing: false`, `snapshot: false`), which change nothing. Any other value, `logger`, `httpsOptions`, an unknown option and an HTTP adapter as the second argument are `NU0006` at the option, each with its reason ([diagnostics](./diagnostics#nu0006)). Since 0.3.0, `abortOnError`, `bufferLogs`, `cors` and `logger` take more values (below). <span class="nu-since">since 0.2.0 (M9)</span>
- **Create options**: `abortOnError` and `bufferLogs` with either value; a global prefix computed at build time from literals and `const`s. <span class="nu-since">since 0.3.0 (M9)</span>

### How `bootstrap()` is written {#how-bootstrap-is-written}

- **How `bootstrap()` is written and called**: `async function` or a `const` of an async arrow function, exported or imported from another file of the application; `bootstrap();`, `void bootstrap();`, `await bootstrap();` in an ES module, and `bootstrap().catch(handler)` whose handler may write `console` lines (`console.error`, `console.log`, ...) and `Logger` lines that do not read the error (its message and stack are Node's text; reading it is NU0006), may set `process.exitCode`, and ends with `process.exit()` or `process.exit(n)`. A failed start (a hook throws, a bad or taken port, a host that does not resolve, a throw after `listen()`) then exits with that status, as on Node. <span class="nu-since">since 0.3.0 (M9)</span>
- **Statements**: `const`s of literals, of `process.env` reads, of expressions over them and arrays of them, in the entry file, the bootstrap's file and the function. <span class="nu-since">since 0.3.0 (M9)</span>
- **Port and host**: `app.listen(port, host)` with the port a number, `process.env.X ?? n` (or `||`), `Number(...)` or `parseInt(..., 10)` of one, a `const` holding one, or a value of `ConfigService` (`get('PORT')`, `get<number>('PORT') || 3000`, `getOrThrow('app.port', { infer: true })`), with Node's `server.listen()` rules for strings and out-of-range ports; the host a string, a `const`, `process.env.X` (alone, `??` or `||`) or a `ConfigService` value. `await app.getUrl()` is Nest's (`0.0.0.0` becomes `127.0.0.1`, `::` becomes `[::1]`). <span class="nu-since">since 0.3.0 (M9)</span>
- **`app.get()`**: `app.get(ConfigService)` (also `app.get<ConfigService<E, true>>(...)` and `app.get(ConfigService<E>)`) with `get` and `getOrThrow` (nested keys, defaults, `{ infer: true }`), and `app.get(SomeProvider)` of a class the application provides, calling its synchronous methods on the instance the controllers get. <span class="nu-since">since 0.3.0 (M9)</span>
- **CORS**: `app.enableCors()`, `app.enableCors(options)` and the `cors` option of `NestFactory.create()` with the `cors` middleware's own semantics (2.8.6): `origin` as `'*'`, a string, `true` or an array of strings, `methods`, `allowedHeaders`/`headers`, `exposedHeaders`, `credentials`, `maxAge`, `preflightContinue` and `optionsSuccessStatus`. <span class="nu-since">since 0.3.0 (M9)</span>
- Statements after `await app.listen()` in bootstrap, such as ``console.log(`Application is running on: ${await app.getUrl()}`)``. <span class="nu-since">since 0.1.0 (M3b)</span>

### Global prefix, shutdown hooks and `module.hot` {#prefix-shutdown-hot}

- `app.setGlobalPrefix(prefix, { exclude })` with Nest's path joining and exclusions (paths and `{ path, method }`, path-to-regexp 8 syntax, the legacy `*` conversion). Unmatched requests get Nest's JSON 404 under the prefix and Express's HTML 404 page elsewhere, as on the real app. <span class="nu-since">since 0.1.0 (M4 quick wins)</span>
- **The 404s of the installed release**: below `@nestjs/platform-express` 12.0.2 a prefix written without a leading slash (`'api'`) gets Express's HTML 404 under it, and below `@nestjs/core` and `@nestjs/platform-express` 12.1.3 an excluded path that no route matches does too, as on the real app ([Version floors](#floors)). <span class="nu-since">since 0.13.0 (M18)</span>
- `app.enableShutdownHooks()`: on `SIGTERM`, `SIGINT`, ... the app runs `onModuleDestroy`, `beforeApplicationShutdown(signal)`, closes the server, runs `onApplicationShutdown(signal)` in Nest's order, and ends killed by the signal (Unix). <span class="nu-since">since 0.1.0 (M4 quick wins)</span>
- webpack's `if (module.hot) { ... }` after `listen` behaves as under plain Node: skipped in CommonJS, a `ReferenceError` that ends the process in an ES module. <span class="nu-since">since 0.1.0 (M4 quick wins)</span>

### The bootstrap as application code {#bootstrap-as-code}

- **The bootstrap as code** (`bootstrap-code`): the entry file's statements are one async function, `bootstrap()` and the functions it calls (in any file) are ordinary functions, and `NestFactory.create()` and the methods of `app` are operations of the binary, run where the code calls them. A helper that takes `app` (`setupApp(app)`), `createApp()` returning it, `let app` assigned in a `try`, `if`, loops and destructuring, a call before `bootstrap()`, `require.main === module`, `bootstrap().then(() => ...)`, `new ExpressAdapter()`, `app.listen(port, host, callback)` with any value, and `enableCors(options)` with options computed at startup. What shapes the routes (`useGlobal*()`, `setGlobalPrefix()`, `enableShutdownHooks()`) is still fixed when the binary is built: each such call must run exactly once, in source order, before `listen()`, or the start fails naming the call. <span class="nu-since">since 0.9.0 (M15)</span>

### Express's layer {#express-layer}

- **Express's layer** (`express-settings`, `express-defaults`): `app.set()`, `enable()`, `disable()` (also on `app.getHttpAdapter().getInstance()`) of `trust proxy` (a port of proxy-addr 2.0.8), `x-powered-by`, `etag` and `query parser`; `@Ip()`, `req.ip`, `req.ips`, `req.protocol`, `req.secure`, `req.hostname`; `bodyParser: false`, `rawBody: true`, `app.useBodyParser()` and `app.use([path, ]json|urlencoded|text|raw(options))` with body-parser 2's options; `app.useStaticAssets(path, options)`. They mount in call order, before what `init()` adds. <span class="nu-since">since 0.9.0 (M15)</span>

### Application middleware, helmet and cookie-parser {#middleware}

- **Application middleware** (`middleware`): `app.use([path, ]fn)` of the application's functions (`(req, res, next)` and `(err, req, res, next)`, `async` too, `next()` last), with the request object the route gets later and the headers it sets on every later reply; helmet 8, run when the application is built with its literal options and replayed on every request; cookie-parser 1.4, ported (cookies, signed cookies, `j:` cookies) and compared with Node on 4,000 generated headers. <span class="nu-since">since 0.9.0 (M15)</span>
- Express middleware after the routes is a runtime extension point (`middleware.rs`), with Express's error flow and Nest's error handler; package services, interceptors and decorators are extension points of the container. <span class="nu-since">since 0.1.0 (M5)</span>

### Nest's ExceptionsZone {#exceptions-zone}

- **ExceptionsZone** (`zone-abort`, `zone-rethrow`, `zone-abort-plain`, `zone-rethrow-plain`, `zone-load`): a constructor or factory that throws in `NestFactory.create()`, and a synchronous method of the application that throws (`app.set()`, `useBodyParser()`, ...), end the start as Nest does: with the default `abortOnError`, status 1, the buffered log lines flushed, and neither the `catch` around `create()` nor the `.catch()` handler run; with `abortOnError: false`, the error reaches the application's `catch`. A throw while the files load exits 1. A `try` around a call the binary would refuse at startup under `abortOnError: false` is an `NU0006`. <span class="nu-since">since 0.10.0 (M16)</span>

### The project and its tsconfig {#project}

- **The project**: the tsconfig and entry file are chosen the way `nest build` and `nest start` choose them (`tsConfigPath`, a solution-style tsconfig's referenced project, the entry mapped back from the build output, Nest monorepo projects; [NU0008](./diagnostics#nu0008)), and an app that installs TypeScript 5 has its tsconfig read with TypeScript 5's defaults and rules ([NU0000](./diagnostics#nu0000)). <span class="nu-since">since 0.3.0 (M9)</span>

### Still refused {#bootstrap-refused}

Other HTTP adapters, `process.argv` and `process.on()`, Sentry and OpenTelemetry setup, compression, express-rate-limit, pino and morgan middleware, a global prefix computed at startup, `query parser` `'extended'`, a logger object as the `logger` option, exception filters and versioning stay located diagnostics, each with its reason. <span class="nu-since">since 0.9.0 (M15)</span>

## Logging {#logging}

### `console` and Nest's `Logger` {#console-and-logger}

- `console.log`/`info`/`debug` (stdout) and `console.error`/`warn` (stderr) with Node's `util.format` and `util.inspect` formatting. <span class="nu-since">since 0.1.0 (M3a)</span>
- **Nest's `Logger`**: `new Logger()` and `new Logger(context)` in the entry file or the bootstrap, their `log`/`error`/`warn`/`debug`/`verbose`/`fatal` lines and the static `Logger.*` ones, read as `ConsoleLogger` reads its arguments; the `logger` option (an array of levels, `true`, `false`), `bufferLogs: true` (flushed by `init()`, `app.flushLogs()` or `Logger.flush()`), `app.useLogger(false | levels | new Logger(ctx))` and `NEST_LOG_LEVEL`. The lines go to stderr in the binary's form ([known differences](./compatibility#behavior-that-is-not-reproduced)). <span class="nu-since">since 0.3.0 (M9)</span>
- **`Logger` as the installed `@nestjs/common` runs it**: below 12.1.1, `fatal` read like `log`, `NEST_LOG_LEVEL` ignored and each `Logger` keeping the levels of its first call; below 12.2.0, `error(message, stack)` read with the older rules; with `bufferLogs`, the lines flushed (or not) when a start fails as `@nestjs/core` before 12.1.1 and 12.1.3 does ([Version floors](#floors)). <span class="nu-since">since 0.13.0 (M18)</span>
- **`Logger` in providers** (`logger-providers`, `difftest/logs.mjs`): a field `logger = new Logger(X.name)` (or a literal, a `const`, nothing, `{ timestamp }`) of a provider or controller and its `log`/`error`/`warn`/`debug`/`verbose`/`fatal` lines with arguments typed as strings, numbers, booleans, `null` or `undefined`, through the same logger as the bootstrap's. <span class="nu-since">since 0.4.0 (M10)</span>
- **The application's own logger** (`bootstrap-app-logger`, `-routes`): `app.useLogger(app.get(AppLogger))` or `await app.resolve(AppLogger)`; Nest's `Logger` then calls its methods as `@nestjs/common` does, Nest's own startup lines included (`NestFactory`, `InstanceLoader`, `RoutesResolver`, `RouterExplorer`, `NestApplication`), also replayed from `bufferLogs` in a one-module application. <span class="nu-since">since 0.9.0 (M15)</span>

## Configuration and the environment {#configuration}

### `@nestjs/config` and `process.env` {#nestjs-config}

- `@nestjs/config`: env files read when the binary starts, with dotenv's parser and `process.env` semantics, and `ConfigService` over the app's configuration factories. <span class="nu-since">since 0.2.0 (M9)</span>
- `process.env.NAME` (and `process.env['NAME']`) in translated code: the environment the binary started with plus what `@nestjs/config` assigned. Writes and computed names are `NU0004`. <span class="nu-since">since 0.2.0 (M9)</span>

`validate` of `ConfigModule.forRoot()`, `fileFilter` and storage engines of multer, and Swagger options that are functions (`operationIdFactory`) stay located diagnostics. <span class="nu-since">since 0.10.0 (M16)</span>

## The JavaScript standard library {#standard-library}

### Strings, numbers, dates, collections, arrays and Node built-ins {#stdlib-groups}

A call is matched by the declaration TypeScript gives its callee, never by its name, and runs as V8 and Node 26 run it, or fails the build with a located `NU0004` that names it ([Diagnostics](./diagnostics) has the full list and what stays refused, [docs/architecture.md](https://github.com/junjuny0227/nest-ultrafast/blob/main/docs/architecture.md#standard-library-calls-m12) the design). Each group has a difftest app of its own, in both modes:

- **Strings, numbers and `Math`** (`stdlib-strings`): the `String.prototype` methods that need no locale data or regular expression (case mapping with Unicode 18.0 and the final sigma, `split`, `replace`/`replaceAll` with strings and `$` patterns, `padStart`, ...), `toFixed`, `toPrecision` and `toString(radix)` digit for digit, `Math.round` and its neighbours, `Number.*`, the URI functions. <span class="nu-since">since 0.6.0 (M12)</span>
- **`Date`** (`stdlib-date`): the constructors, `Date.parse` (V8's ISO parser ported), `Date.UTC`, the UTC getters and setters, `toISOString`, JSON, arithmetic and comparisons; local time exactly where the zone is UTC, else a logged 500. <span class="nu-since">since 0.6.0 (M12)</span>
- **`Map`, `Set` and iteration** (`stdlib-collections`): SameValueZero keys, insertion order, iteration that stays live while the collection changes, `for...of`, spreads and patterns over them, `Array.from`. <span class="nu-since">since 0.6.0 (M12)</span>
- **Arrays, `Object` and `JSON`** (`stdlib-arrays`): array methods with callbacks (an arrow or a top-level function), `sort`/`toSorted` as a port of V8's TimSort (the comparator gets the same pairs in the same order), `Object.keys`/`values`/`entries`/`fromEntries`/`hasOwn`, `JSON.stringify` with a replacer and an indent. <span class="nu-since">since 0.6.0 (M12)</span>
- **Node's built-ins** (`stdlib-node`): `createHash`/`createHmac` (md5 to sha512), `randomBytes`, `timingSafeEqual`, `Buffer` with Node's encodings, POSIX `node:path`, `URL` and `URLSearchParams`, `process.cwd()`, `Promise.allSettled` and `Promise.race`. <span class="nu-since">since 0.6.0 (M12)</span>

Regular expressions, `Intl` and the locale-dependent methods, the `Math` functions V8 computes with its own fdlibm port, and Node's I/O (`node:fs`, `fetch`) stay located diagnostics. <span class="nu-since">since 0.6.0 (M12)</span>

## Databases {#databases}

### Postgres and TypeORM {#typeorm}

The binary talks to Postgres itself, with a client that sends what node-pg 8 sends and reads values as node-pg's type parsers do, and the runtime builds TypeORM's SQL as TypeORM 1.1.3 or 0.3.31 builds it, whichever the app installs ([docs/architecture.md](https://github.com/junjuny0227/nest-ultrafast/blob/main/docs/architecture.md#nestjstypeorm-and-postgres-m13) has the design, [Diagnostics](./diagnostics#nu0010) the full list). Each slice has a difftest app that runs both servers against their own copy of one Postgres database and compares the responses, every statement each sent and the tables afterwards ([Verification](./verification#a-database)), in both modes:

- **The module and raw SQL** (`orm-typeorm-basic`, `orm-typeorm-root`): `TypeOrmModule.forRoot()` and `forRootAsync()` with `type: 'postgres'` and a URL or host, port and credentials (`PG*` variables and node-pg's defaults fill the gaps), `DataSource` injected by type or with `@InjectDataSource()`, `dataSource.query(sql, parameters)` with node-pg's protocol choice, result types and parameter serialization, `QueryFailedError` texts, the startup statements and the pool closed at shutdown. <span class="nu-since">since 0.7.0 (M13)</span>
- **Entities and finds** (`orm-typeorm-read`): `@Entity`, `@Column` and the primary, create-date and update-date columns, `@ManyToOne`/`@OneToMany`/`@OneToOne` with `@JoinColumn`, `TypeOrmModule.forFeature()`, `@InjectRepository()`, and `find`, `findBy`, `findOne`, `findOneBy`, `findOneOrFail`, `findOneByOrFail`, `count`, `countBy`, `exists`, `existsBy` with `select`, `where` (`In`, `Not`, `IsNull`, `LessThan`, `MoreThan`, `Like`, `ILike`, `Between`, `Equal`, `And`, `Or`, ...), `order`, `skip` and `take`. <span class="nu-since">since 0.7.0 (M13)</span>
- **Writes and migrations** (`orm-typeorm-write`, `orm-typeorm-migrate`): `create`, `merge`, `save` (load, compare, `START TRANSACTION`, `INSERT`/`UPDATE ... RETURNING`, `COMMIT`), `insert`, `update`, `delete`; `migrationsRun` with migration classes and a `join(__dirname, '<glob>')` read at build time. <span class="nu-since">since 0.7.0 (M13)</span>
- **Query builders** (`orm-typeorm-qb`): `createQueryBuilder()` with selects, where strings and `:name`/`:...list` parameters, inner and left joins of the main alias's relations, ordering, `skip`/`take` (TypeORM's two-query form with joins), `getMany`, `getOne`, `getCount`, `getManyAndCount`, `getRawMany`, `getRawOne`, and builder inserts (`orIgnore()`), updates and deletes. <span class="nu-since">since 0.7.0 (M13)</span>

Other drivers, TLS, relations loaded with an entity (`relations`, `leftJoinAndSelect`), cascades, `transaction()`, column transformers and `DataSource.getRepository()` stay diagnostics or logged 500s. <span class="nu-since">since 0.7.0 (M13)</span>

### Prisma 7 {#prisma}

The client's TypeScript around the compiler (query serialization and parameterization, the plan interpreter, adapter-pg's conversions, the data mapper, the errors) is ported from 7.10.1, so `@prisma/client`, `prisma` and `@prisma/adapter-pg` must be exactly 7.10.1, and Prisma 6.x and 5.x, which run another engine, are refused by version ([docs/architecture.md](https://github.com/junjuny0227/nest-ultrafast/blob/main/docs/architecture.md#prisma-7-m14) has the design and the rejected alternatives, [Diagnostics](./diagnostics#nu0010) the full list). Each slice has a database difftest app, in both modes:

- **The client and model reads** (`orm-prisma-read`): a class of the application that extends `PrismaClient` with `super({ adapter: new PrismaPg(...) })`, `$connect()` and `$disconnect()`, and `findUnique`, `findFirst` (and their `OrThrow` forms), `findMany` and `count` with scalar filters, `select`, `orderBy`, `take` and `skip`; DateTime, Json, enums and nulls. <span class="nu-since">since 0.8.0 (M14)</span>
- **Relations and the other reads** (`orm-prisma-relations`): `include`, nested `select` and `omit` at any depth, relation filters (`some`, `none`, `every`, `is`), `_count`, `aggregate`, `groupBy`, `cursor`, `distinct`, Decimal and Bytes values. Relations run as Prisma's plans do: one statement per level, a level's children at once. <span class="nu-since">since 0.8.0 (M14)</span>
- **Writes, errors and raw SQL** (`orm-prisma-write`): `create`, `createMany`, `update`, `upsert`, `delete` and their `Many`/`AndReturn` forms with nested writes and the client's internal transaction, its value generators (`now()`, `@updatedAt`, `uuid()`, `cuid()`), `PrismaClientKnownRequestError` (`code`, `meta`, `clientVersion`, `name`), and `$queryRaw`/`$executeRaw` (tagged or of `Prisma.sql`), their `Unsafe` forms, `Prisma.join` and `Prisma.raw`. <span class="nu-since">since 0.8.0 (M14)</span>
- **Interactive transactions** (`orm-prisma-tx`): `$transaction(async (tx) => ..., options)` with `tx` passed to other providers' methods, `isolationLevel`, `maxWait` and `timeout`, a rollback on a thrown error. The callback is the first function value the build hands to package code: it runs later, on a copy of the enclosing method's variables, so it may read only variables the method never assigns again ([docs/architecture.md](https://github.com/junjuny0227/nest-ultrafast/blob/main/docs/architecture.md#function-values-passed-to-package-code-m14)). <span class="nu-since">since 0.8.0 (M14)</span>

The `prisma-client` (TypeScript) generator, other `PrismaClient` options, `$extends`, `$transaction([...])`, a query inside `Promise.all([...])`, BigInt results and reading a Prisma error's text stay diagnostics or logged 500s. <span class="nu-since">since 0.8.0 (M14)</span>

## Authentication {#authentication}

### `@nestjs/jwt` and `@nestjs/passport` {#jwt-and-passport}

- **`@nestjs/jwt`** (`jwt`): `JwtModule.register()` and `registerAsync()`, `JwtService`'s `sign`, `signAsync`, `verify`, `verifyAsync` and `decode` with HS256, HS384 and HS512, jsonwebtoken 9's options and errors (`instanceof TokenExpiredError` too). Tokens are compared by verifying them, not masked ([JWT comparison](./verification#json-web-tokens)). <span class="nu-since">since 0.5.0 (M11)</span>
- **`@nestjs/passport`** (`passport`): strategies that extend `PassportStrategy()` of passport-jwt (every `ExtractJwt` extractor, HMAC `secretOrKey`) and passport-local, their `validate()`, `AuthGuard('name')` and the guards that extend it, with `canActivate` and `handleRequest` overrides, `req.user` and `req.authInfo`. <span class="nu-since">since 0.5.0 (M11)</span>

## File uploads {#file-uploads}

### multer through `@nestjs/platform-express` {#multer}

- **File uploads** (`multer`, `sample-29-file-upload`): the interceptors of `@nestjs/platform-express`, `@UploadedFile(s)`, `MulterModule` and `ParseFilePipe`, over ports of multer 2.5.0, busboy 1.6.0 and append-field compared with Node on 3,607 bodies and 2,400 requests. <span class="nu-since">since 0.10.0 (M16)</span>
- **Uploads need `@nestjs/platform-express` and `@nestjs/common` 12.5.0 or later**: below them the interceptors, `MulterModule` and `ParseFilePipe` are refused naming both releases, since older multer releases and file pipes answer differently; `@UploadedFile()` by itself is accepted ([Version floors](#floors)). <span class="nu-since">since 0.13.0 (M18)</span>
- **`FileTypeValidator` without `skipMagicNumbersValidation`** (`multer`, `sample-29-file-upload`, now the official sample unchanged but the port): the type file-type 22.3.0's `fileTypeFromBuffer()` detects from the uploaded bytes, ported to the runtime with its ZIP reader (every format it knows; none is refused), compared with Node on 92,543 generated, structured and real files, and its inflater on 150,000 deflate streams; `fallbackToMimetype`, `overrideMimeType` (the handler and later validators see the detected type), `errorMessage` and Nest's messages for a detected type, nothing detected and the fallback. The installed file-type must be 22.3.0 exactly, the version every supported `@nestjs/common` pins ([why](https://github.com/junjuny0227/nest-ultrafast/blob/main/docs/architecture.md#version-policy)). <span class="nu-since">since 0.11.0 (M16b)</span>
- **A regular expression `fileType`** in a narrow form: a literal without flags, directly or through a `const`, made of letters, digits, `-`, `_`, space, `.`, `\/`, `\.` and `|`, with `^` or `$` at the ends of an alternative (`/^image\//`). Flags, groups, character classes and other escapes stay refused. <span class="nu-since">since 0.11.0 (M16b)</span>

## OpenAPI: `@nestjs/swagger` {#swagger}

### Decorators and their arguments {#swagger-decorators}

- **`@nestjs/swagger`** (`swagger`): its decorators, which only record metadata, accepted where they are written and left out of the build, after checking that their arguments exist when the class is defined ([supported packages](./packages)). <span class="nu-since">since 0.4.0 (M10)</span>
- **`@nestjs/swagger` arguments**: shorthand properties, spreads of object literals, array elements at a literal index, a regular expression's `source`, `+` of strings, numbers and booleans, and spreads of array literal `const`s ([Diagnostics](./diagnostics#nu0010)). <span class="nu-since">since 0.5.0 (M11)</span>

### Swagger setup {#swagger-setup}

- **Swagger setup** (`swagger-setup`, `sample-11-swagger`): `new DocumentBuilder()....build()` as one chain, `SwaggerModule.createDocument(app, config, options)` and `SwaggerModule.setup(path, app, document, options)` with arguments known when the application is built, also under an `if`, and `@nestjs/swagger`'s compiler plugin under the tsc builder. The build runs the application's modules in Node and keeps what `setup()` answers; the binary serves the document, its JSON and YAML, Swagger UI and swagger-ui-dist's files with Nest's headers, 304, 206 and `HEAD`, and the 404 `@nestjs/platform-express` 12.7.0 and later answer for an asset path that is not in plain form (`serveFiles()`, also for `app.useStaticAssets()`: the installed release decides; a `#` fragment is a [known difference](./compatibility#behavior-that-is-not-reproduced)) ([how and why](https://github.com/junjuny0227/nest-ultrafast/blob/main/docs/architecture.md#swagger-setup-m16)). A `setup()` after `app.listen()` is a located `NU0006`. <span class="nu-since">since 0.10.0 (M16)</span>

## Scheduled jobs and rate limiting {#scheduling-and-rate-limiting}

### `@nestjs/schedule` {#schedule}

- **Jobs declared with decorators** (`schedule`, `schedule-jobs`, `schedule-shutdown`, `sample-27-scheduling`): `ScheduleModule.forRoot()` (with `cronJobs`, `intervals` and `timeouts`), and on methods of providers and controllers `@Cron(expression, options)` with a constant expression (a string, `CronExpression.X`, a `const`) and the options `name`, `timeZone`, `utcOffset`, `waitForCompletion`, `disabled`, `threshold`, `initialDelay` and `unrefTimeout`, `@Interval([name,] ms)` and `@Timeout([name,] ms)`. They are registered, mounted (timeouts, then intervals, then cron jobs) and stopped at shutdown in Nest's order, a `waitForCompletion` job skips ticks while it runs and is awaited at shutdown, and what a job throws is logged as `ERROR [Scheduler]` and stops nothing. <span class="nu-since">since 0.12.0 (M17)</span>
- **Time zones and DST**: cron 4.4.0's parser with its error messages, and its next fire instant with luxon 3.7's rules for the times a DST change skips or repeats, over the IANA time zone database of the oracle Node's ICU (2026e), bundled in the binary; compared with cron and luxon in Node on 158,060 generated cases (every DST change of 2015 to 2036 in 23 zones among them) ([how it works](./how-it-works#scheduled-jobs-and-time-zones)). <span class="nu-since">since 0.12.0 (M17)</span>
- **`SchedulerRegistry` on the declared jobs**: `doesExist()`, `getCronJob()` with the job's `start()`, `stop()`, `lastDate()` and `fireOnTick()`, `getCronJobs()`, `deleteCronJob()`, `getIntervals()`, `getTimeouts()`, `deleteInterval()` and `deleteTimeout()`, with Nest's errors for a missing name. <span class="nu-since">since 0.12.0 (M17)</span>

Jobs made at run time (`new CronJob()`, `addCronJob()`, `addInterval()`, `addTimeout()`), `nextDate()`, importing `cron` and `ScheduleModule.forRootAsync()` stay located diagnostics until M17b; a zone ICU knows that the IANA database lacks (`PST`, `+09:00`) is refused when the job is mounted. <span class="nu-since">since 0.12.0 (M17)</span>

### `@nestjs/throttler` {#throttler}

- **Rate limiting** (`throttler`, `throttler-named`, `throttler-guard`): `ThrottlerModule.forRoot()` and `forRootAsync()` with one or several named throttlers (`ttl`, `limit`, `blockDuration`, `setHeaders`), `errorMessage` and `ipv6SubnetPrefix`; `ThrottlerGuard` as `APP_GUARD` or in `@UseGuards()`; `@Throttle()` and `@SkipThrottle()` on controllers and handlers, `seconds()` to `weeks()`; the 429 with Nest's body, `Retry-After` and the `X-RateLimit-*` headers (also those set before the throw), the default tracker of the installed release (IPv6 masked to /64 since 6.7.0), and `ThrottlerException`. <span class="nu-since">since 0.12.0 (M17)</span>
- **Guards that extend `ThrottlerGuard`**, overriding `getTracker`, `generateKey`, `shouldSkip`, `throwThrottlingException`, `getErrorMessage` or `canActivate`, with `super.` calls. <span class="nu-since">since 0.12.0 (M17)</span>

Redis and application storages, `@InjectThrottlerStorage()`, function options (`skipIf`, `getTracker`, `generateKey`, a function `errorMessage`) and `ignoreUserAgents` stay located diagnostics. <span class="nu-since">since 0.12.0 (M17)</span>

## Packages and versions {#packages-and-versions}

### The package layer {#package-layer}

Official packages, one module per package ([docs/architecture.md](https://github.com/junjuny0227/nest-ultrafast/blob/main/docs/architecture.md#packages)).

- A package layer: each supported package (by import specifier) has a module in the frontend (which exports, which installed versions, how options are read), in the translator (what its modules contribute) and in the runtime (what it does), behind a registry in each half; the core never names a package. A version other than the supported ones, an unsupported method or an option that is not a literal fails the build with `NU0010`, naming the option. <span class="nu-since">since 0.1.0 (M5)</span>
- The three packages are on [Packages](./packages): `@nestjs/serve-static`, `@nestjs/cache-manager` and `@nestjs/event-emitter`. <span class="nu-since">since 0.1.0 (M5)</span>

### The `nest new` app and `@nestjs/observe` {#nest-new-and-observe}

- The app `nest new` scaffolds (`@nestjs/cli` 12.0.15) builds unchanged: it wires `@nestjs/observe` and calls `NestFactory.create(AppModule, { instrument })`. Observe is reproduced unconnected: its startup notice and the `Trace ID:` suffix it adds to Nest's logger lines during a request, compared with real Nest by `difftest/observe.mjs`. Telemetry is never sent, and whatever would connect it fails ([Packages](./packages#nestjs-observe)). <span class="nu-since">since 0.2.0 (M9)</span>

### Version floors {#floors}

- **Floors** (`bootstrap`, the `floor` drift job): `@nestjs/core`, `@nestjs/common` and `@nestjs/platform-express` from 12.5.0 (from 12.0.0 since M18, below), `@nestjs/swagger` from 12.1.2 (the releases e-invoice-eu installs). A later release in the range that changed what the subset does is reproduced as the newer one, and under an older installed release each form that answers differently is refused, naming both versions: a global prefix `exclude` entry ending with `/` before core 12.6.1, `getSchemaPath()`/`refs()` arguments that throw before swagger 12.1.3; multer's differences (platform-express 12.6.1 and 12.7.0, common 12.7.0) are reproduced per installed release ([the table](https://github.com/junjuny0227/nest-ultrafast/blob/main/docs/diagnostics.md#releases-before-a-fix)). <span class="nu-since">since 0.10.0 (M16)</span>
- **M17's floors**: `@nestjs/schedule` from 12.0.0 and `@nestjs/throttler` from 6.6.0 (its first release that accepts Nest 12), under the same rule: the throttler's tracker (6.7.0, 6.8.0) and block order (6.8.0) follow the installed release, and `initialDelay` before schedule 12.0.2, `waitForCompletion` before 12.0.3, a scheduled class behind a `useExisting` alias before 12.0.4 and throttler values that are not positive numbers before 6.7.1 are refused naming both versions. The `floor` drift job pins both. <span class="nu-since">since 0.12.0 (M17)</span>
- **Nest core from 12.0.0**, the whole 12.x major below the tested release (`@nestjs/core`, `@nestjs/common`, `@nestjs/platform-express` `>=12.0.0 <13.0.0`, express `>=5.2.1 <6.0.0`), under the same rule. What changed between 12.0.0 and 12.5.0 and an application of the subset meets is answered as the installed release answers it: the 404s under a prefix without a leading slash (before platform-express 12.0.2) and on excluded paths (before 12.1.3); `errorCode` in exception bodies (before common and core 12.0.2); `ParseUUIDPipe`'s patterns (before common 12.0.2 and 12.0.3); `Logger` (`fatal`, `NEST_LOG_LEVEL` and the levels a `Logger` keeps before common 12.1.1, how `error()` reads a stack before 12.2.0); `ValidationPipe` with a falsy `constructor` key or an array body (before 12.2.0); Express 5.2.1's `redirect()` and `send()` (before express 5.3.0, which platform-express 12.2.0 brings); the check of a `Content-Type` set before Nest's reply (before platform-express 12.1.2 and 12.2.0); the lifecycle hooks' order with property injection (before core 12.4.1); the buffered log lines a failed or listening start flushes (before core 12.1.1 and 12.1.3). Refused naming both releases, because they cannot be reproduced exactly: file uploads before platform-express and common 12.5.0, `ParseUUIDPipe` `version` 1, 2, 6, 8 and `'all'` before common 12.1.2, and, where the application sets log levels, `Logger`s the binary cannot tell apart before 12.1.1. The `floor` drift job runs the whole difftest daily at core 12.0.1, common 12.0.0 and platform-express 12.0.1 (12.0.0's JavaScript) with express 5.2.1, in both modes ([the table](https://github.com/junjuny0227/nest-ultrafast/blob/main/docs/diagnostics.md#releases-before-a-fix), [known differences](./compatibility#behavior-that-is-not-reproduced)). <span class="nu-since">since 0.13.0 (M18)</span>

## By release {#milestone-by-milestone}

The milestones in the order they were built, each with what it brought and where its items are above. Every form a milestone added is compared with real Nest 12.6.3 (since M16 also at the floors where releases differ, since M18 at every Nest core release that changed what the subset does) in both build modes.

- <span id="m0"></span>**M0, the application shape** (released in 0.1.0). Items: [Controllers and routes](#controllers-and-routes), [`NestFactory.create()` and its options](#create-options).
- <span id="m1"></span>**M1, request input and handler logic** (released in 0.1.0). Items: [Controllers and routes](#controllers-and-routes), [Parameters, parse pipes and response metadata](#parameters), [Statements and expressions](#statements-and-expressions).
- <span id="m2"></span>**M2, dependency injection** (released in 0.1.0). Items: [Providers, modules and dependency injection](#dependency-injection), [Statements and expressions](#statements-and-expressions).
- <span id="m3a"></span>**M3a, async code** (released in 0.1.0). Items: [Promises and `await`](#promises-and-await), [`console` and Nest's `Logger`](#console-and-logger).
- <span id="m3b"></span>**M3b, pipes, guards and interceptors** (released in 0.1.0). Items: [Pipes and `ValidationPipe`](#pipes), [Guards](#guards), [Interceptors](#interceptors), [How `bootstrap()` is written](#how-bootstrap-is-written).
- <span id="m4"></span>**M4, custom providers, tokens and dynamic modules** (released in 0.1.0). Items: [Custom providers, tokens and dynamic modules](#custom-providers).
- <span id="m4-quick-wins"></span>**M4 quick wins, the bootstrap calls and the serializer the corpus hit** (released in 0.1.0). Items: [Serialization](#serialization), [Global prefix, shutdown hooks and `module.hot`](#prefix-shutdown-hot).
- <span id="m5"></span>**M5, official packages, one module per package** (released in 0.1.0). Items: [Promises and `await`](#promises-and-await), [Application middleware, helmet and cookie-parser](#middleware), [The package layer](#package-layer).
- <span id="m9"></span>**M9 (first part), the default `nest new` app and `@nestjs/config`** (released in 0.2.0). Items: [`NestFactory.create()` and its options](#create-options), [`@nestjs/config` and `process.env`](#nestjs-config), [The `nest new` app and `@nestjs/observe`](#nest-new-and-observe).
- <span id="m9-main-ts"></span>**M9: the `main.ts` forms and tsconfigs real apps use** (released in 0.3.0). The [real-app corpus](./verification#the-real-app-corpus) showed which ones; each form is compared with real Nest 12.6.3 by the difftest's cases or by `difftest/startup.mjs`, in both modes ([Diagnostics](./diagnostics#nu0006) has what is still diagnosed). Items: [`NestFactory.create()` and its options](#create-options), [How `bootstrap()` is written](#how-bootstrap-is-written), [The project and its tsconfig](#project), [`console` and Nest's `Logger`](#console-and-logger).
- <span id="m10"></span>**M10: the core blockers of the 7 real apps that reach their modules, and `@nestjs/swagger`'s decorators** (released in 0.4.0). Each form is compared with real Nest 12.6.3 by a difftest app of its own, in both modes; what stays a diagnostic is listed per code in [Diagnostics](./diagnostics). Items: [Module scope and classes](#module-scope-and-classes), [Parameters, parse pipes and response metadata](#parameters), [`@Req()` and `@Res()`](#req-and-res), [Statements and expressions](#statements-and-expressions), [Errors](#errors), [`console` and Nest's `Logger`](#console-and-logger), [Decorators and their arguments](#swagger-decorators).
- <span id="m11"></span>**M11: authentication, caught errors and the swagger over-rejections** (released in 0.5.0). Each form is compared with real Nest 12.6.3 by a difftest app of its own, in both modes ([Diagnostics](./diagnostics) has what stays a diagnostic). Items: [Custom providers, tokens and dynamic modules](#custom-providers), [Errors](#errors), [`@nestjs/jwt` and `@nestjs/passport`](#jwt-and-passport), [Decorators and their arguments](#swagger-decorators).
- <span id="m12"></span>**M12: the JavaScript standard library** (released in 0.6.0). Items: [Strings, numbers, dates, collections, arrays and Node built-ins](#stdlib-groups).
- <span id="m13"></span>**M13: Postgres and TypeORM** (released in 0.7.0). Items: [Postgres and TypeORM](#typeorm).
- <span id="m14"></span>**M14: Prisma 7** (released in 0.8.0). The owner decided on 2026-12-16 to run Prisma through its own query compiler, the Rust crate the generated client ships as WebAssembly, linked into the runtime at the client's engine hash (`d1b3f37`), accepting what it costs: the Rust version nest-ultrafast builds with rose from 1.88 to 1.89 (the lowest that builds the crate, measured), and the engine from 4.8 to 12.1 MB ([the design and the rejected alternatives](https://github.com/junjuny0227/nest-ultrafast/blob/main/docs/architecture.md#prisma-7-m14)). Items: [Prisma 7](#prisma).
- <span id="m15"></span>**M15: the bootstrap as application code** (released in 0.9.0). The M15 scope report counted 456 diagnostics in the bootstrap code of the real-app corpus (317 visible, the others behind TypeScript errors), most of them code the statement reader of 0.3.0 did not describe. M15 compiles the bootstrap like any other code of the application, and makes the application a value ([docs/architecture.md](https://github.com/junjuny0227/nest-ultrafast/blob/main/docs/architecture.md#the-bootstrap-as-application-code-m15) has the design and the rejected alternatives, [Diagnostics](./diagnostics#nu0006) the full list). Each slice has difftest apps and `difftest/startup.mjs` scenarios of its own, compared with real Nest 12.6.3 in both modes. Items: [The bootstrap as application code](#bootstrap-as-code), [Express's layer](#express-layer), [Application middleware, helmet and cookie-parser](#middleware), [Still refused](#bootstrap-refused), [`console` and Nest's `Logger`](#console-and-logger).
- <span id="m16"></span>**M16: e-invoice-eu's Nest layer** (released in 0.10.0). e-invoice-eu was the closest real app (32 diagnostics, no services); its routes are thin Nest code over its own library and about 110k lines of npm JavaScript, which stay located refusals. Each slice is compared with real Nest 12.6.3 in both modes, and at the floors where the releases differ. Items: [e-invoice-eu's forms](#e-invoice-eu-forms), [Nest's ExceptionsZone](#exceptions-zone), [`@nestjs/config` and `process.env`](#nestjs-config), [multer through `@nestjs/platform-express`](#multer), [Swagger setup](#swagger-setup), [Version floors](#floors).
- <span id="m16b"></span>**M16b: `FileTypeValidator` reading the file's bytes** (released in 0.11.0). Items: [multer through `@nestjs/platform-express`](#multer).
- <span id="m17"></span>**M17: `@nestjs/schedule` and `@nestjs/throttler`** (released in 0.12.0). The packages 24 and 18 of the real apps import, and the only blockers of the official sample `27-scheduling`. Each form is compared with real Nest in both modes and at the floors: HTTP answers by the difftest, the lines jobs write by `difftest/schedule.mjs`, cron's time arithmetic by generated tests against Node. Items: [`@nestjs/schedule`](#schedule), [`@nestjs/throttler`](#throttler), [Version floors](#floors).
- <span id="m18"></span>**M18: Nest core from 12.0.0** (released in 0.13.0). The owner's wish of 2026-12-18: the whole 12.x major below the tested release, by M16's rule rather than a wider range. The 17 releases before 12.5.0 (12.0.0 to 12.4.2) were diffed and probed against real Nest; each difference the subset can meet follows the installed release, the rest is refused naming both releases, and a daily `floor` drift job runs at 12.0.1 (12.0.0's JavaScript) in both modes. Three fixes apply at the newest release too: a `Content-Type` of `text/json` set before Nest's reply now gets Nest's warning, a JSON-like one (`application/problem+json`) is kept instead of replaced, and Express's 404 after middleware set headers sends one `Content-Type`. Items: [Version floors](#floors), [Global prefix, shutdown hooks and `module.hot`](#prefix-shutdown-hot), [`console` and Nest's `Logger`](#console-and-logger), [multer through `@nestjs/platform-express`](#multer).
