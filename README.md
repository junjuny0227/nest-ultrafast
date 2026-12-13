# nest-ultrafast

Build an unchanged NestJS application as a native executable.

nest-ultrafast reads the TypeScript sources of a NestJS app and produces a native Rust binary
that answers HTTP requests the way the same app does on Node.js. Nothing in the
application changes. You run `nest-ultrafast build` in place of `nest build`. The idea comes
from [rlaope/spring-ultrafast](https://github.com/rlaope/spring-ultrafast), which does
the same for Spring Boot.

If nest-ultrafast cannot translate something, the build fails. It names the construct with
an `NUxxxx` code and a `file:line:column`, and never falls back to a partial or
approximate binary.

## Status

Pre-alpha. Milestones **M0**, **M1**, **M2**, **M3** (async code, then pipes, guards
and interceptors) and **M4** (custom providers, tokens and dynamic modules, then the
bootstrap and serializer quick wins) are done; **M5** (support for official packages)
has its layer and three packages: `@nestjs/serve-static`, `@nestjs/cache-manager` and
`@nestjs/event-emitter`. Eight nestjs/nest samples build unchanged; `01-cats-app`,
`20-cache`, `21-serializer`, `24-serve-static`, `25-dynamic-modules` and
`30-event-emitter` answer like real Nest on their corpus cases, and CI checks every one
of them on every push.

M0, the application shape:

- Controllers registered in a root module (`@Module({ controllers: [...] })`).
- Route handlers with `@Get`, `@Post`, `@Put`, `@Patch` and `@Delete`. Sync and `async`
  handlers both work.
- A bootstrap of `NestFactory.create(AppModule)` plus `app.listen(port)`, where the port
  is a number or `process.env.NAME ?? number` (or `||`).

M1, request input and handler logic:

- Route parameters as whole path segments (`@Get(':id')`, `@Controller('users/:userId')`),
  percent-decoded like Express.
- `@Param()`, `@Query()`, `@Body()` and `@Headers()`, with or without a property name.
  The query string is parsed like Express 5 (`querystring`), the body like Nest's default
  JSON and urlencoded parsers, including Nest's 400 for malformed JSON.
- `ParseIntPipe`, `ParseFloatPipe` and `ParseBoolPipe` (as a class or `new X()`), with
  Nest's 400 bodies.
- `@HttpCode(n)` (a number or an `HttpStatus` member) and `@Header(name, value)`.
- Handler bodies in a defined JavaScript subset: `const`, `if`/`else`, `return`,
  `throw new NotFoundException(...)` (and `HttpException` and its other built-in
  subclasses), literals, template literals, property reads, `+`, `===`, `!==`, `&&`,
  `||`, `??`, `!`, `?:`, `String()`, `Number()` and `JSON.stringify()`. They compile to
  Rust over a runtime value type that keeps JavaScript's semantics.

M2, dependency injection:

- `@Injectable()` class providers and constructor injection by type (the token
  TypeScript writes into `design:paramtypes`), into controllers and providers.
- Several modules with `imports` and `exports`, re-exported modules, and Nest's
  visibility rules. Singletons, one instance per declaring module.
- `onModuleInit` and `onApplicationBootstrap`, in Nest's order.
- Stateful services: class fields with initializers, `this.field` reads and writes,
  `this.method()`, `this.provider.method()`, `let`, assignment, `++`/`--`, arithmetic
  and comparisons, object spread, `push`, and `find`/`findIndex`/`filter`/`map` with
  arrow functions. Arrays and objects are shared by reference as in JavaScript, and a
  lock keeps Node's guarantee that two requests' code never interleaves.
- The resolution runs in a runtime container (`di.rs`); the build runs the same
  container on the app's graph, so wiring that Nest rejects at startup (missing
  provider, not exported, provider or module cycle, unknown export, ...) fails the
  build with `NU0009` and Nest's own message, at its source.
- Still no scopes, `forwardRef` or exception filters (custom providers and dynamic
  modules came with M4).
  Using any of them is a build error with a located `NUxxxx` code (see
  [docs/diagnostics.md](docs/diagnostics.md)). Three kinds of request are not handled
  yet and get a logged 500 instead of a different answer: urlencoded bracket keys,
  compressed bodies and UTF-16/32 JSON.

M3a, async code:

- `async` handlers, service methods and lifecycle hooks, `await`, returned promises
  (Nest awaits a handler's result), `Promise.resolve()` and `Promise.all()` over an
  array or `array.map(...)`. Promises run on a microtask queue with V8's job order, so
  async calls that interleave at their `await`s (and lose updates, or not) do so as in
  Node. A rejection, before or after an `await`, becomes Nest's exception reply.
- The realm lock covers a request's whole run, every `await` included, as Node's event
  loop does for code that waits for no I/O: requests on different connections never
  interleave. See [docs/architecture.md](docs/architecture.md#the-realm-lock-and-await).
- `console.log`/`info`/`debug` (stdout) and `console.error`/`warn` (stderr) with Node's
  `util.format` and `util.inspect` formatting.
- A promise must be awaited, returned or passed to `Promise.all`/`Promise.resolve`;
  `.then()`, `new Promise()`, `Promise.race()` and friends, async callbacks and
  `for await` fail the build with `NU0004`.

M3b, pipes, guards and interceptors:

- Pipe classes of the application (`PipeTransform`, sync or async, with dependencies),
  `@UsePipes` on controllers and handlers, pipes on parameters, `app.useGlobalPipes()`
  and `APP_PIPE`, applied in Nest's order (global, class, method, parameter) and with
  Nest's `ArgumentMetadata` (`type`, `data`, `metatype`).
- `ValidationPipe` with class-validator DTOs: `IsString`, `IsInt`, `IsNumber`,
  `IsBoolean`, `IsNotEmpty`, `IsOptional`, `Min`, `Max` and `Length`, and the options
  `whitelist`, `forbidNonWhitelisted`, `transform`, `disableErrorMessages`,
  `forbidUnknownValues`, `skipMissingProperties` and `stopAtFirstError`. The 400 bodies
  match Nest's, message order included.
- Guards (`CanActivate`, sync or async) with `@UseGuards` on controllers and handlers,
  `app.useGlobalGuards()` and `APP_GUARD`; `context.switchToHttp().getRequest()` (read
  and write its properties, e.g. `request.user`); `Reflector` `get`,
  `getAllAndOverride` and `getAllAndMerge` over `SetMetadata`, `Reflector.createDecorator()`
  and decorator helpers such as the sample's `@Roles`; Nest's 403 `Forbidden resource`.
- Interceptors (`NestInterceptor`, `intercept()` sync or async) at every level,
  returning `next.handle()` with the RxJS operators `map` and `tap`, and `Date.now()`
  for timing. The order is Nest's: guards, interceptors before `next.handle()`, pipes,
  the handler, interceptors after it (innermost first). See
  [docs/architecture.md](docs/architecture.md#guards-interceptors-and-pipes).
- Statements after `await app.listen()` in bootstrap, such as
  ``console.log(`Application is running on: ${await app.getUrl()}`)``.
- Other RxJS operators (`catchError`, `timeout`, ...), `ExecutionContext` methods
  other than the ones above, other class-validator decorators and validation options
  fail the build with a located diagnostic.

M4, custom providers, tokens and dynamic modules:

- Custom providers `{ provide, useValue }`, `{ provide, useFactory, inject }` (sync and
  `async` factories, `{ token, optional: true }`), `{ provide, useClass }` and
  `{ provide, useExisting }`, under class, string and symbol tokens; exports by token.
- `@Inject(token)` on constructor parameters and on properties, and `@Optional()`.
- Dynamic modules of the application: a static method such as `register(options)` that
  returns `{ module, imports, providers, controllers, exports, global }`. Every call is a
  module of its own, with its own arguments, as in Nest; `@Global()` and `global: true`
  modules are visible everywhere and initialize first.
- `useClass` of another class than the parameter's type is called through the token:
  the build sees from the resolved graph which dependencies are not always their type's
  class and calls their methods by name on whatever instance the container made. See
  [docs/architecture.md](docs/architecture.md#how-a-class-holds-a-dependency-static-dynamic-value).
- Wiring Nest rejects with these tokens (an unknown or unexported token, a factory's or
  alias's missing dependency, an unknown property dependency, an unknown exported token)
  fails the build with Nest's message, word for word.
- Dynamic modules of packages (`TypeOrmModule.forRoot()`, `JwtModule.register()`, ...),
  `forwardRef()`, `ConfigurableModuleBuilder`, async dynamic modules of the application,
  and a value injected where the code calls methods (`useValue: mockService` for a class
  type) fail the build with a located `NU0005`.

M4 quick wins, the bootstrap calls and the serializer the corpus hit:

- `app.setGlobalPrefix(prefix, { exclude })` with Nest's path joining and exclusions
  (paths and `{ path, method }`, path-to-regexp 8 syntax, the legacy `*` conversion).
  Unmatched requests get Nest's JSON 404 under the prefix and Express's HTML 404 page
  elsewhere, as on the real app.
- `app.enableShutdownHooks()`: on `SIGTERM`, `SIGINT`, ... the app runs
  `onModuleDestroy`, `beforeApplicationShutdown(signal)`, closes the server, runs
  `onApplicationShutdown(signal)` in Nest's order, and ends killed by the signal (Unix).
- webpack's `if (module.hot) { ... }` after `listen` behaves as under plain Node:
  skipped in CommonJS, a `ReferenceError` that ends the process in an ES module.
- `ClassSerializerInterceptor` over the application's entities with class-transformer's
  `@Exclude()`, `@Expose()` (fields and getters) and `@Transform()`; `new` of the
  application's own classes, `Object.assign()`, and `randomUUID()` of `node:crypto`.

M5, official packages, one module per package
([docs/architecture.md](docs/architecture.md#packages)):

- A package layer: each supported package (by import specifier) has a module in the
  frontend (which exports, which installed versions, how options are read), in the
  translator (what its modules contribute) and in the runtime (what it does), behind a
  registry in each half; the core never names a package. A version other than the
  supported ones, an unsupported method or an option that is not a literal fails the
  build with `NU0010`, naming the option.
- `@nestjs/serve-static` 12.1.1: `ServeStaticModule.forRoot(...options)` with `rootPath`
  (also computed from `__dirname` or `import.meta.url`), `serveRoot`, `useGlobalPrefix`,
  `exclude` and the `serveStaticOptions` of `express.static`. The runtime reproduces
  serve-static 2.2.1 and `send` 1.2.1 byte for byte: content types, `ETag`,
  `Last-Modified`, `Cache-Control`, conditional requests, ranges, `HEAD`, index files,
  extensions, dotfiles, directory redirects, path traversal, the `index.html` fallback
  with `exclude`, and how its errors reach Nest's exception filter or Express's 404.
- `@nestjs/cache-manager` 12.0.5 (on cache-manager 7.2.9 and keyv 5.6.0):
  `CacheModule.register()` with `ttl` (milliseconds) and `isGlobal`, the in-memory cache
  injected as `CACHE_MANAGER` or `Cache` (`get`, `set`, `del`, `clear`),
  `CacheInterceptor` on controllers, handlers or as `APP_INTERCEPTOR`, and `@CacheTTL()`
  and `@CacheKey()`: keys from `request.originalUrl` of `GET` requests, TTLs and expiry
  as Keyv computes them, `X-Cache: HIT`/`MISS`.
- `@nestjs/event-emitter` 12.0.3 (on eventemitter2 6.4.9): `EventEmitterModule.forRoot()`,
  `emit` and `emitAsync` of the injected `EventEmitter2`, and `@OnEvent()` listeners in
  providers and controllers with `priority` and `prependListener`, subscribed at
  bootstrap in the real loader's order, each wrapped so that its error is logged and
  stops nothing.
- In the core: `await new Promise(resolve => setTimeout(resolve, ms))`, a real timer
  during which other requests run, as on Node's event loop.
- Express middleware after the routes is a runtime extension point now
  (`middleware.rs`), with Express's error flow and Nest's error handler; package
  services, interceptors and decorators are extension points of the container.
- Not yet: `forRootAsync()`/`registerAsync()`, `renderPath`, `setHeaders`,
  `transformIndexHtml`, regular expressions in `exclude`, cache stores, wildcard or
  async listeners, and every other package (`NU0005` as before).

Observed so far, against NestJS 12.6.3 on Express 5.3.0 and Node 26:

- `difftest/apps/hello-world` matches on **28/28** cases, `difftest/apps/params` on
  **104/104**, `difftest/apps/di` on **45/45**, `difftest/apps/async` on **46/46**,
  `difftest/apps/pipeline` on **59/59**, `difftest/apps/providers` on **43/43**,
  `difftest/apps/bootstrap` on **56/56**, `difftest/apps/serve-static` on **60/60**,
  `difftest/apps/cache-manager` on **60/60** and `difftest/apps/event-emitter` on
  **30/30** (with stdout): status, headers and body byte for byte, after the normalization in
  [docs/difftest.md](docs/difftest.md).
  `node difftest/wiring.mjs` matches Nest's startup error on **14/14** wiring fixtures,
  and `node difftest/shutdown.mjs` Nest's shutdown hook output and exit on **3/3**
  signals.
- The corpus runner (`npm run corpus`) builds all 39 nestjs/nest sample apps at a pinned
  commit: **8/39 build, 6 match** (5/39 and 3 before M5, 1/39 at M4 and M3b).
  `01-cats-app` matches real Nest on **20/20** cases, `20-cache` on **15/15**,
  `21-serializer` on **12/12**, `24-serve-static` on **23/23**, `25-dynamic-modules` on
  **15/15** (its random ids are masked, nothing else) and `30-event-emitter` on **17/17**
  (its listener's `console.log` compared). `08-webpack` and `34-hmr-esm` build, but the real apps exit
  right after listening (`module.hot` in an ES module), so there is nothing to compare.
  The other 31 stop with located diagnostics (`unsupported`), none crashes: 28 of them
  need the runtime of a package
  (TypeORM, Mongoose, GraphQL, microservices, websockets, Fastify, Swagger, ...) and 3
  need larger core features (a Babel build, a standalone application context,
  server-sent events). Per-app results are in `corpus/results.json`; see
  [corpus/README.md](corpus/README.md#current-state-839-build-6-match).
- CI (`.github/workflows/ci.yml`, GitHub Actions on Ubuntu, Node.js 22) runs the tests,
  rustfmt, clippy, the difftest, the wiring and shutdown checks and a `rust-version`
  (1.88) check on every push to `main` and every pull request, and the corpus parity
  guard: it builds every app committed as `matches` in `corpus/results.json` with
  `node corpus/run.mjs` from a fresh `results.json` and fails unless each is `matches`
  with every case matched.
  The difftest apps' generated builds (`difftest/apps/*/.nest-ultrafast/target`) and the
  corpus checkout are cached.
- `crates/nest-ultrafast-runtime/tests/js_semantics.rs` compares the runtime's JavaScript
  semantics (number formatting, `JSON.parse` errors, property order, `+`, query and body
  parsing, `console.log` formatting) with a real Node.js process on thousands of
  generated inputs.
- Release binaries are about 1.1 to 1.3 MB on macOS (hello-world 1,169,760 bytes, params
  1,302,752, di 1,302,992).

No benchmarks have been run. The difftest prints a "spawn to first TCP accept" time for
both servers, but that is a single sample from a correctness run, not a benchmark.

## Quick start (from a checkout)

Requirements: Rust 1.88 or newer, Node.js 22 or newer.

```sh
npm install                      # TypeScript 6.0.3 for the frontend, NestJS for the difftest app
cargo build -p nest-ultrafast-cli     # builds ./target/debug/nest-ultrafast

# Translate and build <app>/dist/app (release profile)
./target/debug/nest-ultrafast build --app difftest/apps/hello-world
PORT=3000 ./difftest/apps/hello-world/dist/app

# Print the IR and the generated Rust instead of building
./target/debug/nest-ultrafast build --emit --app difftest/apps/hello-world

# Build the generated code without optimizations (compiles faster)
./target/debug/nest-ultrafast build --debug --app difftest/apps/hello-world
```

`nest-ultrafast build` options:

| Option        | Meaning                                                            |
| ------------- | ------------------------------------------------------------------ |
| `--app <APP>` | Application root, the directory with `tsconfig.json` (default `.`) |
| `--out <OUT>` | Where to put the executable (default `<app>/dist/app`)             |
| `--emit`      | Print the IR and the generated Rust, build nothing                 |
| `--debug`     | Build the generated crate without `--release`                      |

The generated Cargo project goes in `<app>/.nest-ultrafast/` (with its own `target/`). The
CLI finds `frontend/index.mjs` and `crates/nest-ultrafast-runtime` relative to its own source
checkout. Set `NEST_ULTRAFAST_FRONTEND` or `NEST_ULTRAFAST_RUNTIME` to point elsewhere.

## Pipeline

```
 NestJS app (unchanged TypeScript)
        │
        ▼
 frontend/            Node + TypeScript 6.0.3 compiler API, full type check
        │             records facts: modules, providers, controllers, constructor tokens,
        │             decorators, paths, parameters, Node's load order,
        │             guards/interceptors/pipes, DTO rules, metadata,
        │             method bodies (a JavaScript subset, read into IR statements)
        │             └─ unsupported code ──► NUxxxx diagnostics, build fails
        ▼
 JSON IR              versioned (irVersion 10), crates/nest-ultrafast-translate/src/ir.rs
        │
        ▼
 nest-ultrafast-translate  Nest semantics without JS evaluation:
        │             path joining, status codes, @Header order, exceptions, route order;
        │             DI wiring checked with the runtime's container (NU0009);
        │             method bodies lowered to Rust over the runtime's JS value type,
        │             async ones to async blocks resumed by the microtask queue
        ▼
 <app>/.nest-ultrafast/    generated Rust crate (src/main.rs + Cargo.toml)
        │
        ▼
 cargo build          links nest-ultrafast-runtime (hyper; Express 5 routing, body parsing
        │             and res.send; Nest pipes, ValidationPipe, guards, interceptors
        │             and exceptions; the DI container;
        │             JavaScript values, promises and console.log)
        │
        ▼
 <app>/dist/app       native executable
```

See [docs/architecture.md](docs/architecture.md) for why the layers are split this way.

## Before and after

`difftest/apps/params/src/users.controller.ts`, unchanged Nest code:

```ts
@Delete(':id')
@HttpCode(204)
remove(@Param('id', new ParseIntPipe()) id: number) {
  if (id === 0) {
    throw new NotFoundException(`User ${id} not found`);
  }
  return { removed: id };
}
```

An excerpt of `cargo run -q -p nest-ultrafast-cli -- build --emit --app difftest/apps/params`:

```rust
    /// `@Delete(":id")` remove (src/users.controller.ts:28)
    fn remove(self: &Arc<Self>, mut v_id: Value) -> Outcome {
        let this = self;
        if (Value::Bool(js::strict_equals(&v_id.clone(), &Value::Number(0.0)))).truthy() {
            return Err(Thrown::builtin(404, "Not Found", &[js::template(&["User ", " not found"], &[v_id.clone()])?]));
        }
        return Ok(Value::object(vec![("removed", v_id.clone())]));
        Ok(Value::Undefined)
    }

// ...
        .route(Route::pipeline(Method::Delete, "/users/:id", 204, Handler { route: Arc::new(RouteInfo { class_name: "UsersController", handler_name: "remove", class_metadata: Metadata::new(vec![]), handler_metadata: Metadata::new(vec![]) }), guards: [global_guards.clone()].concat(), interceptors: [global_interceptors.clone()].concat(), params: vec![ParamSpec { index: 0, extract: |req| req.param("id"), metadata: ArgumentMetadata { param_type: ParamType::Param, data: Some("id"), metatype: Metatype::Global("Number") }, pipes: [global_pipes.clone(), vec![pipeline::parse_pipe(pipes::parse_int)]].concat() }], arity: 1, call: Box::new({ let c = Arc::clone(&users_controller); move |args: Vec<Value>| c.remove(args[0].clone()) }) }))
```

Each JavaScript operation is one call into the runtime's `js` module, which follows
JavaScript's rules: `===` on numbers, `${id}` through `String()`, the object key order
of `{ removed: id }`. `ParseIntPipe` answers `x` with Nest's
`{"message":"Validation failed (numeric string is expected)","error":"Bad Request","statusCode":400}`,
and the 204 drops the body the way Express does.

## Verification

```sh
cargo test --workspace                                      # unit + end-to-end tests (needs npm install)
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
npm run difftest                                            # = node difftest/run.mjs
node difftest/run.mjs hello-world                           # one app
node difftest/wiring.mjs                                    # NU0009 against Nest's startup errors
node difftest/shutdown.mjs                                  # enableShutdownHooks() against Nest (Unix)
npm run corpus                                              # = node corpus/run.mjs (network on first run)
```

`npm run difftest` builds each difftest app twice, once with `tsc` (the Node oracle) and
once with `nest-ultrafast build`, sends both the same requests and compares the responses.
See [docs/difftest.md](docs/difftest.md). CI runs every command above; of the corpus
it runs the apps committed as matching and requires them to match (the full corpus
records measurements rather than pass/fail gates).

## Roadmap

1. ~~**M1**: request input (`@Param`, `@Query`, `@Body`, `@Headers`, parse pipes,
   `@HttpCode`, `@Header`) and handler logic.~~ Done.
2. ~~**M2**: dependency injection (providers, constructor injection, module imports).~~
   Done.
3. ~~**M3**: async handlers and services, `console.log` (M3a); pipes, `ValidationPipe`,
   guards and interceptors (M3b).~~ Done.
4. ~~Parity with nestjs/nest's `sample/01-cats-app`.~~ Done (20/20 corpus cases).
5. ~~**M4**: custom providers, `@Inject` tokens and dynamic modules of the application.~~
   Done.
6. ~~Bootstrap quick wins: `setGlobalPrefix`, `enableShutdownHooks`, `module.hot`,
   `ClassSerializerInterceptor` and `randomUUID()`.~~ Done (corpus 5/39 build, 3 match).
7. **M5**: official packages, one module each. The layer, `@nestjs/serve-static`,
   `@nestjs/cache-manager` and `@nestjs/event-emitter` are done (corpus 8/39 build,
   6 match).
8. Exception filters and the remaining core bootstrap calls (`NestFactory.create()`
   options, server-sent events, standalone application contexts).
9. Growing the [corpus](corpus/README.md) of nestjs/nest sample apps that build and pass,
   and the [compat ledger](compat/README.md) of nestjs/nest's own tests.

## Layout

```
crates/nest-ultrafast-cli/        `nest-ultrafast` binary: runs the frontend, translator and cargo
crates/nest-ultrafast-translate/  IR types, Nest semantics, Rust code generation
crates/nest-ultrafast-runtime/    what generated apps link: JS values, promises, console,
                             DI container, routing, body parsing, pipes, ValidationPipe,
                             guards, interceptors, exceptions, serializer,
                             Express res.send and middleware, packages/ (one
                             module per supported package), hyper server,
                             shutdown signals
frontend/                    TypeScript frontend (Node, typescript 6.0.3) → JSON IR or diagnostics
difftest/run.mjs             differential test runner
difftest/lib.mjs             oracle/candidate comparison, shared with the corpus runner
difftest/wiring.mjs          NU0009 diagnostics against Nest's startup errors
difftest/shutdown.mjs        enableShutdownHooks() hook order and exit against Nest
difftest/cases/<app>.json    requests per app
difftest/apps/<app>/         unchanged NestJS apps
corpus/                      nestjs/nest sample apps: list, runner (run.mjs), results.json
.github/workflows/ci.yml     CI
compat/                      plan for porting nestjs/nest's own tests
docs/                        architecture, diagnostics, difftest
```

## License

Apache-2.0. See [LICENSE](LICENSE).
