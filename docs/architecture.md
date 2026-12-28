# Architecture

`nest-ultrafast build --app <dir>` runs three stages:

1. **frontend** (`frontend/`, Node.js). Reads the app with the TypeScript compiler API
   and prints either the IR or a list of diagnostics as JSON.
2. **translate** (`crates/nest-ultrafast-translate`). Parses the IR, checks the wiring and
   applies Nest semantics once by lowering it to LIR (the lowered program).
3. **attach** (`crates/nest-ultrafast-cli/src/engine.rs`). Appends the encoded LIR to a
   copy of the prebuilt engine and writes `<app>/dist/app`, with no Rust compiler
   involved. See [Engine mode](#engine-mode).

`crates/nest-ultrafast-cli` is only glue. It spawns `node frontend/index.mjs --app <dir>`,
renders diagnostics, calls the translator and attaches the program.

`nest-ultrafast build --native` (the default until M7) replaces stage 3: the translator
prints the LIR as one Rust source file, the CLI writes the generated project to
`<app>/.nest-ultrafast/` (it skips files whose contents are unchanged, so cargo stays
incremental) and runs `cargo build` against `crates/nest-ultrafast-runtime` (`--release`
unless `--debug` is given), then copies the binary to `<app>/dist/app`. See [One
lowering, two backends](#one-lowering-two-backends).

Each application gets its own cargo target directory, `<app>/.nest-ultrafast/target`, so
building one app never invalidates another's. `NEST_ULTRAFAST_CARGO_TARGET_DIR` points
every native build at one directory instead; CI sets it, because after a runtime change
the runtime crate then compiles once per feature set rather than once per app (measured
on `params`: 9.4 s of cargo after a runtime change, 1.0 s after an app change, so the
runtime is about 90% of it). Sharing works only because the generated package is named
`nest-ultrafast-app-<FNV-1a 64 of the app directory>`: with one name for every app, every
project has the same package id and the same relative sources, cargo gives them one
fingerprint, and the next app gets the previous app's binary as up to date (seen as
0.1 s "builds" in the first measurement).

## Layer responsibilities

Each layer owns one kind of knowledge. When a behavior is wrong, there is one place to fix it.

### frontend: facts about the TypeScript program

- Loads the project the way `nest build` and `nest start` do (`project.mjs`, whose top
  comment cites the `@nestjs/cli` 12 code it follows): `nest-cli.json` or, without one,
  the Nest monorepo workspace whose project has the directory as `root`; the tsconfig its
  `tsConfigPath` names, else a tsc builder's `configPath`, else `tsconfig.build.json`,
  else `tsconfig.json`; for a solution-style tsconfig (`files: []` and `references`), the
  first referenced project whose program holds the entry; and as the entry the source
  file TypeScript emits to the file `nest start` runs (`<outDir>/<sourceRoot>/<entryFile>.js`,
  found with `ts.getOutputFileNames`), else `<sourceRoot>/<entryFile>.ts`
  ([NU0008](diagnostics.md#nu0008-project-setup)). Rejected: guessing the layout from the
  file system, which read another program than the one the app builds on 6 apps of the
  real-app corpus.
- Runs a full type check. A program that `tsc` rejects is reported as `NU0000` and is
  not translated. The check uses the frontend's own TypeScript (6.0.3), not the
  application's ([why](#why-typescript-6)), but reads the tsconfig with the rules of the
  TypeScript major the application installs: for TypeScript 5, the `TYPESCRIPT_5` table
  in `project.mjs` gives the options the tsconfig leaves unset TypeScript 5's defaults
  (derived by diffing TypeScript 6.0.3's `computedOptions` and deprecations against
  5.9.3's) and keeps what `composite` implied when it turns `composite` off to emit in
  memory. On the [real-app corpus](../corpus/real/README.md#typescript-5-apps), 12 of the
  13 apps whose own `tsc` passes but stopped here now get past it
  ([NU0000](diagnostics.md#nu0000-typescript-error)).
- Runs in a Node process the CLI starts with `--max-old-space-size=16384`: the largest
  corpus app (twenty, about 70,700 type errors) needs about 6 GB, more than Node's
  default heap. It is a limit, not a reservation; `NEST_ULTRAFAST_NODE_OPTIONS` replaces
  it. Rejected: sizing it from the machine's memory, which needs a crate or a second
  Node start for a number that only caps growth.
- Identifies decorators and `NestFactory` by **symbol resolution**: where the symbol is
  declared (`@nestjs/common`, `@nestjs/core`), not its local name. So
  `import { Get as Read }` works, and a local function named `Get` is not mistaken for
  Nest's.
- Records what it finds: the modules reachable from the root (in Nest's scan order) with
  their `imports`, `providers`, `controllers` and `exports` arrays as written, each
  provider's and controller's constructor tokens, fields and methods, each
  controller's routes in declaration order, raw path arguments, the HTTP method,
  `@HttpCode` and `@Header` arguments, each parameter's decorator, property name and
  pipes, and source locations.
- Records a constructor parameter's **token** the way TypeScript writes it into
  `design:paramtypes`: the class for a class type, `Object` for an interface, a type
  alias or an `import type`, `String` for `string`, and so on. Nest resolves by exactly
  this value, so the token is a fact about the program, not a guess. What the swc, rspack
  and webpack builders write instead, and which one `nest build` runs, is in
  `frontend/lib/builder.mjs` and `design-type.mjs`.
- Records each dependency's **token**: what `@Inject(token)` names (a class, a string,
  or a `const` holding a string or a `Symbol()`; every `Symbol()` call is a token of its
  own), else the `design:paramtypes` value above; `@Optional()`; whether it is a
  constructor parameter or an `@Inject()` property; and its **usage** from the declared
  type: an `object` whose methods the code calls (a class of the application, or a type
  with methods), or a `value` (anything else: options objects, strings, arrays), which
  the class reads and writes like a field.
- Reads custom providers (`{ provide, useClass | useValue | useFactory (with inject) |
  useExisting }`) and **dynamic modules of the application**: a call such as
  `CounterModule.register({ name: 'users' })` in `imports` is followed into the static
  method, which must be one `return { module, imports, providers, controllers, exports,
  global }`. Each call is one module of its own (Nest identifies dynamic modules by
  reference); its arguments are recorded with the method's parameter names, and the
  provider values and factories inside may read those parameters.
- Records **what a class reference evaluates to while decorators run**
  (`frontend/lib/loadorder.mjs`). It emits the program in memory (TypeScript decides
  which imports survive as `require`s), walks the files from the entry file the way
  Node loads them, and marks a reference to a class whose file is still loading as
  `undefined` (CommonJS) or as a `ReferenceError` (an ES module, or a class declared
  further down the same file). That is how circular imports break Nest apps, and it is
  what Nest's errors for them report. `module: preserve` counts as ES modules (it keeps the
  `import`s as written; read as CommonJS, the load order held only the entry file), and an
  import of a file without imports or exports (a script) is followed by resolving its name.
- Reads each method body into IR statements and expressions (`frontend/lib/handler.mjs`).
  This is a faithful transcription of a JavaScript subset (`const`/`let`, `if`/`else`,
  `return`, `throw new <HttpException>`, literals, templates, property reads and
  assignments, `++`/`--`, arithmetic and comparisons, `===`, `!==`, `&&`, `||`, `??`,
  `!`, `?:`, object spread, `this.field`, `this.method()`, `this.provider.method()`,
  `async` methods and `await`, `push`/`find`/`findIndex`/`filter`/`map` with an arrow
  function, `String()`, `Number()`, `JSON.stringify()`, `Promise.resolve()`,
  `Promise.all()`, `console.log()`), not an evaluation. Identifiers are resolved by
  symbol, so a parameter, a local and the global `String` cannot be confused with each
  other, and a method call is resolved to the class that declares it through the type
  checker.
- Uses the type checker to keep promises where nest-ultrafast can follow them: an
  expression whose type is a promise may only be awaited, returned (from an async
  method, a method typed to return a promise, or a route handler), or passed to
  `Promise.all([...])`, `Promise.all(array.map(...))` or `Promise.resolve()`. A promise
  anywhere else could be dropped while rejected, which crashes Node with an unhandled
  rejection; nest-ultrafast does not reproduce that crash, so it rejects the code
  (`NU0004`).
- Reads the bootstrap calls as facts too: `app.setGlobalPrefix()`'s prefix and its
  `exclude` entries (path, method, Nest's legacy-wildcard conversion, checked against
  path-to-regexp 8's syntax), the signal list of each `app.enableShutdownHooks()` call,
  and whether the entry file runs as an ES module, which decides what webpack's
  `if (module.hot) { ... }` block does under plain Node (skipped in CommonJS, a
  `ReferenceError` in an ES module).
- Reads the classes that translated code creates with `new` (entities): fields,
  constructor, getters, and class-transformer's `@Exclude`/`@Expose`/`@Transform`, for
  `ClassSerializerInterceptor`.
- Does **not** interpret those facts. For example, it does not join
  `@Controller('/items/')` with `@Put('/one/')`, and it does not decide which `@Header`
  wins. The raw facts go into the IR.
- Rejects everything outside the supported subset with an `NUxxxx` diagnostic
  ([diagnostics.md](diagnostics.md)).

### translate: Nest semantics

`crates/nest-ultrafast-translate/src/nest.rs` holds the Nest rules that need no JavaScript
evaluation:

- **Path joining**, as Nest's route path factory does it. Every part gets a leading
  slash, empty segments disappear, and the result is never empty
  (`'/items/' + '/one/'` → `/items/one`).
- **Status**: the `@HttpCode()` argument, else 201 for `POST` and 200 for everything else.
- **`@Header` order**: decorators apply bottom-up, so Nest sets the headers bottom to top
  and the topmost of two `@Header`s for the same name wins.
- **Exceptions**: the built-in `HttpException` subclasses and their status and default
  description (`NotFoundException` → 404, `"Not Found"`).
- **Parameter decorators**: which request part each reads (`@Headers('X-Token')` reads
  `req.headers['x-token']`) and which pipes run on it.
- **Global prefix**: `RoutePathFactory.create` with `setGlobalPrefix()`: a route keeps
  the prefix unless an `exclude` entry matches its path (without the prefix, through
  path-to-regexp 8, case-insensitive, optional trailing slash) and its method, then the
  parts are joined as above.
- **Registration order**: module by module, controller by controller (in `controllers`
  array order), method by method (in declaration order). Express uses the first matching
  route, so this order is observable. In the hello-world app, the second
  `@Get('count')` is unreachable.

`wiring.rs` turns the IR's modules and classes into the runtime's `di::Graph` and
resolves it with the runtime's own container (see [Dependency injection](#dependency-injection)).
Whatever Nest would reject while it starts becomes an `NU0009` diagnostic at the import,
export or constructor parameter it is about.

`lower.rs` then applies all of that, and every method body, once: its result is the
lowered program (LIR), which both backends take ([Engine mode](#engine-mode)).
`codegen.rs` prints a `main.rs` from LIR alone: one Rust struct per provider and
controller (the dependencies its code calls and its fields), one Rust method per method
of the class, the graph and a factory per class for the container, and an `App` built
from `Route`s in the program's order. `codegen/body.rs` prints each function's stack code
back as Rust over the runtime's JavaScript value type, one runtime call per instruction
(`Binary{add}` is `js::add(&a, &b)?`; a `TypeError` propagates with `?` like a
JavaScript throw; an arrow callback is a Rust closure); see [The native backend: Rust
from LIR](#the-native-backend-rust-from-lir). Comments in the generated code point back
to the TypeScript source lines.

### runtime: Express, Nest and JavaScript semantics

`crates/nest-ultrafast-runtime` is everything observable on the wire, written to match a
NestJS 12 app on `@nestjs/platform-express` (Express 5) on Node:

- `di.rs`: Nest's dependency injection container (see below).
- `realm.rs`: the realm lock, one thread of JavaScript at a time (see below).
- `js/promise.rs`: promises, `async` functions and the microtask queue (see
  [Promises and await](#promises-and-await)).
- `js/inspect.rs`: `console.log`/`console.error`, a port of Node's `util.format` and
  `util.inspect` (no colors, `depth: 2`, `breakLength: 80`, `compact: 3`, as `console`
  formats for a pipe), compared with real Node by `tests/js_semantics.rs`.
- `js/`: JavaScript values. Arrays and objects are shared by reference and mutable in
  place. Strings are UTF-16 code units, numbers print with
  `Number.prototype.toString`, objects keep JavaScript's property order (integer-like
  keys first) and know whether they have a prototype (`String(req.query)` throws).
  `JSON.stringify` drops `undefined` and escapes like V8; `JSON.parse` reports V8's exact
  error messages, which Nest sends back for a malformed body.
- `router.rs`: Express 5 matching for literal segments and whole-segment `:name`
  parameters. It is case-insensitive, allows one optional trailing slash, compares the
  raw path and percent-decodes parameters (`decodeURIComponent`); a parameter that does
  not decode is a 400, even for a route of another method, as in Express.
- `path_pattern.rs`: the rest of path-to-regexp 8's syntax (`*name` wildcards, `{...}`
  optional groups, `\` escapes, a parameter after text in its segment), for the paths of
  `setGlobalPrefix()`'s `exclude`. The translator uses it at build time to decide which
  routes keep the prefix (`RoutePathFactory`'s `isExcluded`), and the runtime to decide
  who answers a request no route matched.
- `querystring.rs`: `req.query` with Node's `querystring.parse` (Express 5's `"simple"`
  parser): repeated keys become arrays, `+` is a space, malformed escapes fall back to
  Node's lenient decoder.
- `body.rs`: Nest's default `json()` and `urlencoded({ extended: true })` parsers (since
  M15 also the application's `json`/`urlencoded`/`text`/`raw` parsers with body-parser 2's
  options, `rawBody`, under paths). They run before routing: `type-is` content-type matching, charsets, the 100kb
  limit, the strict JSON mode (and its rewritten V8 message), an empty body as `{}`.
- `request.rs`: what `@Param`, `@Query`, `@Body` and `@Headers` read, including Node's
  rules for repeated request headers (`cookie` joined with `; `, `user-agent` first wins,
  `set-cookie` an array).
- `pipes.rs`: `ParseIntPipe`, `ParseFloatPipe`, `ParseBoolPipe` and their 400 bodies.
- `pipeline.rs`: Nest's router execution context for a route with guards,
  interceptors or pipes (see [Guards, interceptors and pipes](#guards-interceptors-and-pipes)),
  `ExecutionContext`, `Reflector` and `ArgumentMetadata`.
- `validation.rs`: `ValidationPipe` with the class-validator rules of a DTO.
- `js/rx.rs`: the Observable an interceptor returns, with `map` and `tap`.
- `exception.rs`: `HttpException.createBody`, the built-in subclasses' constructor and
  `BaseExceptionFilter`: key order `message, error, statusCode`, an object response
  sent as is, `{"statusCode":500,"message":"Internal server error"}` for anything else.
- `dispatch.rs`: body parsers, then routes in registration order, then the handler. Nest
  sets the status and the `@Header` headers before the pipes run, so they stay on a 400
  from a pipe. An unmatched request gets `Cannot <METHOD> <originalUrl>` as a 404. With
  `app.setGlobalPrefix()`, Nest mounts that not-found handler only under the prefix
  (`app.use(prefix, router)`) and on each excluded route's path (`app.all(path)`); any
  other unmatched request falls through to Express's `finalhandler`, whose HTML 404 page
  `express::final_handler_not_found` reproduces. Between the routes and that handler run
  the Express layers that modules mounted in `onModuleInit` (`middleware.rs`, see
  [Packages](#packages)); an error passed down the stack (`next(err)`) goes to Nest's
  error handler, which maps it (`mapException`) and answers through
  `BaseExceptionFilter`, keeping the headers earlier layers set.
- `middleware.rs`: Express's model of that part of the stack. A `Layer` is one
  `app.use()`/`app.get()` entry with `handle` (`(req, res, next)`) and `handle_error`
  (`(err, req, res, next)`); errors are `http-errors` objects, errors Nest maps
  (`SyntaxError`, the router's `URIError`) or thrown exceptions.
- `packages/`: what supported packages do at run time, one module each
  ([Packages](#packages)); since M15 `packages/cookie_parser.rs`, cookie-parser 1.4
  ported. `packages/serve_static` is `@nestjs/serve-static`'s Express
  loader: serve-static 2.2.1 and `send` 1.2.1 (index files, extensions, dotfiles,
  `ETag`/`Last-Modified`/`Cache-Control`, conditional requests, ranges, `HEAD`, path
  traversal), the `index.html` fallback and the missing-file handler.
- `js/path.rs` and `js/date.rs`: Node's `path` (`normalize`, `join`, `resolve`,
  `dirname`, `extname`) and `Date`'s `toUTCString` and HTTP-date parsing, for `send`.
- `express.rs`: `res.send` semantics. It sets `X-Powered-By: Express`, the
  `Content-Type` (`text/html; charset=utf-8` for text, `application/json; charset=utf-8`
  for JSON), `Content-Length` and the weak ETag (SHA-1, base64, like the `etag`
  package). It handles request freshness (`If-None-Match`, `Cache-Control: no-cache`)
  with `304`, strips the entity headers on 204/304, empties the body on 205, serves
  `HEAD` from the `GET` route without a body, and sends `Content-Length: 0` for a
  handler that returns `null` or `undefined`.
- `serializer.rs`: `ClassSerializerInterceptor` as an interceptor whose `map` runs
  class-transformer's `instanceToPlain` on the handler's value. Instances of the
  application's entities (`js/class.rs`: a class made by translated `new X()`, with its
  getters and its `@Exclude`/`@Expose`/`@Transform` metadata) are told apart from plain
  objects by the class they carry, as class-transformer tells them apart by their
  constructor.
- `js/crypto.rs`: `randomUUID()` of `node:crypto`, a version-4 UUID from the operating
  system's random source (`/dev/urandom`), formatted as Node does.
- `server.rs`: a hyper HTTP/1.1 server on a multi-threaded tokio runtime. Without a
  host it binds dual-stack IPv6 if possible, like Node, and falls back to IPv4; with one
  (`app.listen(port, host)`) it resolves and binds that. A failed `accept()` concerns one
  connection, never the process; without a free descriptor the waiting connections are
  taken with a spare one and closed, as libuv does. Header values are read as
  Latin-1, as Node does. After `listen`, it runs the bootstrap's remaining statements;
  if they throw (an ES module's `module.hot`), it prints the error and exits with 1, as
  Node does for the rejected `bootstrap()`, or with the status of the bootstrap's
  `.catch()` handler ([The bootstrap](#the-bootstrap-maints)).
- `wire.rs`: the connection's stream, between the socket and hyper. It follows the bytes
  as Node's parser reads them; at the first one Node refuses, and at an end inside a
  request, hyper sees the end of the stream and the client Node's own answer. hyper is
  more lenient in places, and tells the service only that a body failed, so checks in the
  service would come too late. hyper gets a head, a chunk's size and a trailer only whole,
  and no chunk extensions or trailers, which the application cannot see and hyper limits
  more tightly than Node.
  The stream also owns the socket and decides when the connection ends. hyper does not read
  while the application works, so the connection's task then reads the socket itself (up to
  64 KiB ahead, Node's `highWaterMark`): a reset frees the socket at once, bytes Node
  refuses end the connection, and after the client's `FIN` every request that came whole
  still runs, as in Node. A service whose request's body broke off returns an error, which
  ends hyper's connection. Rejected: hyper's own end-of-stream check, which drops a request
  whose body is being handed over, and its half-close support alone, which does not notice
  a client that left an event stream or a slow handler.
  From the signal on, `server.rs` gives Express's answers `Connection: close` when the
  installed adapter does (`closesOnShutdown`). hyper ends there, but Node has already
  started the requests that came behind such an answer: the client gets its close, and a
  new hyper connection without a socket runs them (`Connection::runs_on`).
- `payload.rs`: the one owner of a request's body. An adapter runs until something wants
  the body (a parser, multer) and says up to which limit; `payload.rs` reads that much and
  drops the rest. What nobody asked for is dropped after the answer. Rejected: reading the
  body first with a limit per route, since guards, middleware and 404s answer before a
  body arrives, and the limit is the parser's, not the route's.
- `io.rs` (M13): the process's one tokio runtime, which the HTTP server runs on too, and
  the I/O translated code waits for outside the realm. `io::spawn(work, complete)` runs a
  database round trip as a task without the realm; its completion is one event-loop
  callback that takes the realm, settles the promise and drains the microtask queue, as
  a socket's `data` callback does on Node's loop. A request whose handler is still waiting
  is answered when that callback settles it; container factories and lifecycle hooks wait
  for theirs (`io::wait`).
- `pg/` (M13): a Postgres client that behaves like node-pg 8.23.1
  ([below](#nestjstypeorm-and-postgres-m13)).
- `packages/prisma/` (M14): Prisma 7.10.1's client around Prisma's own query compiler,
  behind the runtime's default cargo feature `prisma` ([below](#prisma-7-m14)).
- `cors.rs`: the `cors` middleware (2.8) that Nest's Express adapter mounts for
  `app.enableCors()` and the `cors` option, before the body parsers.
- `boot.rs` (M15): the application value `NestFactory.create()` returns and the methods
  of `app` as operations of the binary, the state they build and the checks at `listen()`
  ([The bootstrap as application code](#the-bootstrap-as-application-code-m15)).
- `settings.rs` (M15): Express's settings (`trust proxy` with ports of proxy-addr 2.0.8,
  ipaddr.js 1.9.1 and forwarded 0.2.0, `x-powered-by`, `etag`, `query parser`) and the
  headers application middleware leaves for every later reply.
- `log.rs`: Nest's `Logger` as far as the binary writes its lines: `ConsoleLogger`'s
  reading of the arguments, the levels (`Logger.overrideLogger()`, `NEST_LOG_LEVEL`),
  the `bufferLogs` buffer and its flush, and the request hook `@nestjs/observe` uses to
  end a line with the trace id; since M15 also the application's own logger, whose
  methods it calls as `@nestjs/common`'s `Logger` does.
- `signal.rs`: `app.enableShutdownHooks()`. The signal handler (installed with
  `signal(2)`) only writes the signal's number to a socket pair; the accept loop reads
  it and runs Nest's `close(signal)`: `onModuleDestroy` and
  `beforeApplicationShutdown(signal)` on a thread of their own, while it goes on
  accepting (Node's event loop answers new clients during an async hook too), the HTTP
  server's `close()` (idle connections at once, busy ones after their response),
  `onApplicationShutdown(signal)`, each through
  the container in Nest's order (`Plan::shutdown_groups`: modules in reverse of the init
  order, levels descending, `Promise.allSettled` per level). Then it restores the
  default action and re-raises the signal, so the process ends killed by it, as Nest's
  `process.kill(process.pid, signal)` makes Node end.

A few request shapes are not implemented (urlencoded bracket keys, compressed bodies,
UTF-16/UTF-32 JSON). The runtime answers them with a 500 and a message on stderr instead
of answering something different from Nest; see
[diagnostics.md](diagnostics.md#requests-the-build-cannot-see).

## The bootstrap (`main.ts`)

`frontend/lib/bootstrap.mjs` reads the entry file and the bootstrap function; nothing of
them runs at build time. What it reads splits into what is known when the application is
built and what only the started binary knows:

- **At build time**: the root module, the enhancers of `useGlobal*()`, the global prefix
  and its exclusions, the CORS options (since M15 they may be computed at startup), the
  `NestFactory.create()` options, the shutdown signals, the `.catch()` handler's exit
  status. They must be literals or `const`s of
  literals (`isPure`), so the build can fold them; the prefix in particular is part of
  every route's path, which the translator joins once. A prefix from `process.env` or
  `ConfigService` is a diagnostic that says so. Rejected: building the route table when
  the binary starts, which would move Nest's path joining and exclusions from the
  translator into the runtime for one call.
- **When the binary starts**: `process.env` reads, `ConfigService` values,
  `app.get(Provider)` calls and `Logger` lines. `BootCode` compiles the statements
  between `NestFactory.create()` and `app.listen()` into one function of the program
  (`Bootstrap::before_listen` in LIR), with `compileExpression` for the pure leaves, so
  the port and host can be computed from configuration and the provider methods run on
  the container's instances. It runs once the instances exist and before the lifecycle
  hooks, where Nest's `listen()` runs `init()`. The port follows Node's
  `server.listen()` (`runtime/tests/listen_port.rs` compares it with Node on generated
  values).

Three choices, and what they replaced:

- **`bootstrap().catch()` must end with `process.exit()`.** Then the exit status of a
  failed start is the handler's, whatever is still open. A handler that only sets
  `process.exitCode` leaves the decision to Node's event loop: Node exits when nothing
  is left open, which depends on what the failed start left behind (a listening socket,
  timers). Rejected: modelling Node's open handles to guess that; such handlers are a
  diagnostic instead.
- **The `cors` middleware is reproduced, not configured.** `runtime/src/cors.rs`
  follows `cors` 2.8.6 option by option, and the headers it sets keep their place right
  after `X-Powered-By`, also when the handler later sets the same header, as Express's
  `setHeader()` does. An answered preflight is a 204 with `Content-Length: 0`, and hyper
  never writes `Content-Length` on a 204 or 304. `server.rs` therefore sends a marker
  header of the same length (`x-nu-zero-len0`) in its place, and the connection's writer
  renames it on the wire; it scans the bytes only while such a response is on its way.
  Rejected: a documented known difference, since every app with CORS would differ on
  every answered preflight.
- **Nest's `Logger` is reproduced in `log.rs`, Nest's own startup lines are not.** The
  application's lines (levels, contexts, the static methods, `bufferLogs`,
  `useLogger()`) are what an operator reads, so `difftest/startup.mjs` compares them with
  real Nest; Nest's `[InstanceLoader]`/`[RoutesResolver]` lines describe Nest's own work,
  which the binary does not do ([known differences](diagnostics.md#known-differences)).
  A logger object (pino, an application class) would run code the build does not
  translate, so it is a diagnostic. Since M15 the application's own logger class is
  translated code, and Nest's lines go to it where their order is fixed
  ([below](#the-applications-own-logger-m15)).

### The bootstrap as application code (M15)

The statement reader above describes a bootstrap as a list of forms. The real-app corpus
showed how far that reaches: in the M14 measurement (`57473f4`), 21 of the 41 measured
apps stopped at `main.ts`, most of them on ordinary code around the calls (a `setupApp(app)` helper, `if
(config.swagger)`, `let app; try { ... }`, `createApp()` in another file, a listen
callback). M15 changes what the bootstrap is instead of adding forms.

**What Nest does, in fixed phases.** Whatever code surrounds them, Nest's startup has two
fixed points. `NestFactory.create(M, options)` scans the module graph from `M`, creates
every instance and logs the `InstanceLoader` lines. `app.listen()` runs `init()`: the
lifecycle hooks, the `cors` option (`applyOptions`), the default body parsers
(`registerParserMiddleware`), the modules' middleware, the router, Nest's not-found and
error handlers; then `server.listen()`, the callback on `'listening'`, and only then does
its promise resolve. Everything else in `main.ts` is ordinary asynchronous JavaScript that
Node runs once.

**The design: the bootstrap is application code, and `app` is a value.**

- **Frontend.** The entry file's executable statements become one async function (IR
  `bootstrap.entry`), compiled by the same compiler as method bodies, in a boot mode.
  `bootstrap()`, `setupApp(app)` and `createApp()`, in any file of the application, are
  ordinary top-level functions (`Op::CallFunction`). So `if`, `try`, `let`, loops,
  destructuring and closures in `main.ts` are whatever the language subset already
  supports, and a diagnostic of bootstrap code is reported statement by statement.
- **`NestFactory.create(M, options)`** is IR `nestCreate`, LIR `Op::Boot`, runtime
  `boot::create()`: the backend's create hook (the logger options, `Container::create`)
  runs at that point of the code and returns a `ClassRef::App` value. `M` and the options
  that decide the container (`logger`, `bufferLogs`, `abortOnError`, `instrument`) are
  fixed when the binary is built, since the module graph is read from `M` then; a `cors`
  option may be computed at startup.
- **`app.<method>(...)`**, on a value whose type is Nest's application
  (`INestApplication`, `NestExpressApplication`), is IR `app`, LIR `Op::Boot { call }`
  (`BootCall`), runtime `boot::call()`: one implementation both backends share. The
  methods are of two kinds:
  - **values at startup**: `enableCors(options)` (read as the `cors` middleware reads
    them; an `origin` function stays refused), `listen(port, host, callback)` (any value
    expression, Node's `server.listen()` rules), `get(Token)`, `resolve(Token)`,
    `getUrl()`, `useLogger()`, `flushLogs()`, Express's settings, parsers, static files
    and middleware;
  - **build-time facts checked at run time**: `useGlobalPipes/Guards/Interceptors(new
    X())`, `setGlobalPrefix(prefix)` and `enableShutdownHooks()` shape the routes and
    their enhancer chains, which the binary fixes when it is built. Each call site is
    fixed at build, as before; at `listen()` the runtime checks that every site ran
    exactly once, in source order, and otherwise refuses the start, naming the site
    (status 1). `if (flag) app.useGlobalInterceptors(...)` therefore works when the branch
    runs and is a located startup refusal when it does not.
- **`listen()`.** The backend's listen hook builds the routes (what `main()` did before),
  binds, spawns the accept loop on the `io` runtime, runs the callback, then resolves. Code
  after `await app.listen()` runs before any request is served, because the bootstrap
  holds the realm as Node's loop would be busy with it. After the entry function settles,
  the process serves until it is stopped.
- **ExceptionsZone** (M16). In Nest, `NestFactory.create()` (`ExceptionsZone.asyncRun`
  around the scan and the instances) and every synchronous method of the application (the
  exception proxy, `createExceptionZone` in `nest-factory.js`) run in a zone: a throw is
  logged by `ExceptionHandler`, `Logger.flush()` writes what `bufferLogs` kept, and the
  teardown is `process.exit(1)`, so no `catch` and no `.catch()` handler of the application
  runs; under `abortOnError: false` the teardown rethrows. The binary mirrors it in
  `runtime/src/boot.rs` (`zoned`, `exceptions_zone`): the frontend passes the option's
  value (IR `abortOnError`, LIR `noAbortOnError`), every `Op::Boot` of a method of Nest's
  application and `app.useLogger()`/`app.flushLogs()` go through the zone, and a failed
  `NestFactory.create()` (`di::CreateError`, which keeps the error a constructor or factory
  threw) exits or rejects with that error. What Nest does not zone is not zoned: the
  Express instance's methods (`BootCall` `express: true`), `json(options)` and
  `cookieParser(secret)` (called before `app.use()`), `app.listen()` and `app.resolve()`
  (async: a rejection). In the subset only values computed at startup throw in a method
  (a `trust proxy` address proxy-addr refuses, a `limit` bytes cannot read), and the binary
  refuses those values rather than reproducing the library's error, so its refusal cannot
  be caught the way Nest's rethrown error is: a `try` around such a call (under
  `abortOnError: false`, or outside the zone) is refused at build (NU0006,
  `checkCaughtRefusals` in bootstrap.mjs, through the application's functions too).
  Rejected alternatives: making these refusals catchable errors would need the library's
  exact error text (V8's `TypeError` messages of proxy-addr, bytes, body-parser) for every
  input, and treating every refusal as a plain rejection (as until M16) ran the
  application's `.catch()` handler where Nest exits with status 1.
  The runtime never ends the process itself: the teardown is a value, `Thrown::Exit(1)`
  (`boot::exit`), that no `catch` and no `finally` of the application handles (like a
  refusal, `catchable()` is false in the VM and in native code); from then on the
  microtask queue and the waits for I/O stop (`boot::exiting`), as Node runs no
  JavaScript after `process.exit()`, and the binary's entry point (`boot::finish`, the
  statement form's `main()`, `App::run`) exits with the status. Rejected: calling
  `process::exit` inside the runtime, which ended any process that ran the library
  (a unit test of a failed `NestFactory.create()` killed the whole test binary) and kept
  the outcome out of the types; and an exit flag alone, without a value travelling up,
  which would let the rest of the throwing code run.
- **Failed starts.** A rejection of the entry function is Node's unhandled rejection
  (status 1), or what the `.catch()` handler does.

The statement reader stays for the forms it reads, so the apps and scenarios proven with
it before M15 run unchanged; a bootstrap it does not describe goes through the new path.
Both share the runtime's create and listen phases. The code path came with IR 24 and LIR 18
([history/milestones.md](history/milestones.md#ir-versions)).

Rejected:

1. **Growing the statement pattern**: splitting the bootstrap at `create` and `listen`
   into a before and an after function. It cannot follow `createApp()`, `let app; try {
   app = await NestFactory.create(...) }`, `listen()` in a helper or a branch, or a listen
   callback: each puts a split point inside other code.
2. **Inlining the helpers at build time** (partial evaluation of the bootstrap). Branches
   over values known only at startup (the environment, configuration) need a second
   interpreter beside the compiler, which duplicates it.
3. **Making the globals and the prefix dynamic.** Routes, enhancer chains and prefixed
   paths are fixed by the translator and the wiring check at build; a router built at
   startup would be a milestone of its own. A global prefix computed at startup stays
   refused, as the owner decided for M15.

**Registration order.** Express runs its stack in the order things were mounted, and so
does the binary (`dispatch::Stage`). What the application mounts while the bootstrap runs
(`app.use()`, `useBodyParser()`, `useStaticAssets()`, `enableCors()`, parsers through
`app.use(json())`) goes first, in call order; Express's settings apply to every request.
`init()` then adds, in Nest's order: the `cors` option, Nest's default JSON and urlencoded
parsers (each skipped when the application mounted a parser of that name, anywhere, as
`isMiddlewareApplied` decides), the modules' middleware, the routes, and Nest's not-found
and error handlers.

**A lesson: a guard that outlived its statement.** Create and listen run hooks while the
bootstrap holds the realm, so B1 made the realm re-entrant per thread. Its
`realm::released(f)` took the held guard into a local, ran `f` (the wait for I/O), then
relocked; the guard moved into that local stayed alive until the end of the function, so
every wait for I/O kept the realm locked. An I/O completion (a callback that enters the
realm) ran only when it won the short unlock window before the relock, sometimes only
after node-pg's 10-second idle timer ended the wait. Every local gate passed; the daily
drift workflow on `e007012` caught it, because `orm-typeorm-root` took 10 seconds to its
first accept and its statement log lost the pool's `Terminate`. The fix (`220cd1e`) drops
the guard before `f` runs, and `realm::tests::released_frees_the_realm_for_other_threads`
(another thread must enter the realm while it is released; with the old body it fails
after 5 seconds) keeps it. Two things to keep: a guard moved into a binding lives to the
end of the binding's scope, not of the statement; and a timing bug can show only as a
different statement log, which is one reason the difftest compares it.

### Express's layer (M15)

`app.set()`, `enable()` and `disable()` (on `app` or on
`app.getHttpAdapter().getInstance()`), the body parsers and `useStaticAssets()` are read by
the boot mode of the compiler and become `BootCall`s; their values may be computed at
startup. Express reads its settings per request, and so does `settings.rs`: `trust proxy`
(a boolean, a hop count, an address list with proxy-addr's names, CIDR and netmask forms)
decides `@Ip()`, `req.ip`, `req.ips`, `req.protocol`, `req.secure` and `req.hostname`
through ports of proxy-addr 2.0.8, ipaddr.js 1.9.1 and forwarded 0.2.0; `x-powered-by`
applies to every reply (404s, CORS, static files, `@Res()`); `etag` and `query parser`
change `res.send` and `req.query`. The parsers reuse `body.rs` with body-parser 2.4's
options (`limit` read as bytes 3.1 reads it); with `rawBody: true` Nest's `verify`, which
keeps `req.rawBody`, is on the parsers Nest creates (its defaults and `useBodyParser()`),
not on the application's own `express.json()`, as in Nest. `useStaticAssets()` is
`express.static`, reusing `packages/serve_static`; from `@nestjs/platform-express` 12.7.0
Nest wraps it in `serveFiles()`, which passes a path that is not in plain form (an empty
or dot segment, a backslash, an escaped `/`, `\`, letter, digit or `-._~`) on to the next
handler. The build reads the release `@nestjs/core` loads and the static layer follows
it (LIR `Bootstrap.serveFiles`), so the binary answers as the installed release does at
12.0.x and at 12.7.x alike ([releases before a fix](diagnostics.md#releases-before-a-fix)).
The difference is one check on the path, so it is modelled rather than refused (as
multer's version flags are). Nest checks `req.url`, `#` fragment included; the binary's
HTTP layer (hyper with the `http` crate's URI parser) drops the fragment before any of its
code runs and keeps no raw request line, so a fragment that makes the target non-plain
(`/hello.txt#/../x`) is a [known difference](diagnostics.md#known-differences), as is the
`req.url` of a target with a fragment or in absolute-form. Rebuilding the raw target would
mean framing HTTP/1 requests in front of hyper, a second parser.

As with CORS, these are ports compared with Express, not configurations of a Rust
library: a setting changes several observable things at once (`trust proxy` changes the
protocol, the host and the address), and the difftest compares each. `query parser
'extended'` (qs's nested objects) is refused: a port of qs is its own piece of work, and
urlencoded bodies with bracket keys already answer a logged 500 for the same reason.

### The application's own logger (M15)

`app.useLogger(app.get(AppLogger))` (or `await app.resolve(AppLogger)`) makes `log.rs`
send every line to the provider's methods, called by name as `@nestjs/common`'s `Logger`
calls them (`Target::App`): an instance's `log(message, ...params, context)`, the static
methods' arguments unchanged, `debug`, `verbose` and `fatal` only if the class has them.
Nest's own startup lines go to it too: `Starting Nest application...`, the
`InstanceLoader` lines, `RoutesResolver`'s and `RouterExplorer`'s lines (computed when the
binary is built, in translate's `nest.rs`, `route_lines`: container order, the global
prefix, excluded routes, controllers without routes) and `Nest application successfully
started`, in Nest's order.

The hard part is the `InstanceLoader` lines. Nest logs `<Module> dependencies
initialized` from inside `createInstances()`'s `Promise.all` over the modules, so their
order is the order in which Nest's injector settles each module's promises, not the
container's order. Measured against real Nest 12.6.3 with a scratch harness:
`AppModule { imports: [MC, Empty] }` with a dependency chain MC → MB → MA logs MA, Empty,
MB, MC, AppModule; the same modules imported flat log AppModule, Empty, MA, MB, MC; an
async factory with two `await`s in MA gives AppModule, Z, MA, MB. So the design supports
the application's logger exactly where the lines it receives come in an order Nest fixes:
`useLogger()` after `NestFactory.create()` without `bufferLogs` (the `InstanceLoader`
lines were written by Nest's default logger before), and `bufferLogs: true` in an
application of one module (one `InstanceLoader` line). The forms where several modules'
`InstanceLoader` lines reach the application's logger, a logger object as the `logger`
option and `bufferLogs` with more than one module, are refused at the call with that
reason.

Rejected:

1. **A port of the injector's schedule**, tick for tick (`injector.js` is 1,132 lines in
   Nest 12.6.3, with barriers and deferred loads). It is exact only for the version it was
   written against, and every Nest release could move it.
2. **Running Nest's injector at build time on a stub of the module graph** to record the
   order. An async factory's timing (two `await`s above) changes the order, and the build
   cannot run the application's factories.
3. **Writing the lines in container order.** That is a silently different answer.

A logger that extends `ConsoleLogger` is refused as well: `super.log()` prints Nest's own
line format, which the binary writes in its own form, and its protected hooks
(`getTimestamp()`, ...) are not reproduced. Nest hands `ExceptionsHandler`'s entry for an
error that is no `HttpException` to the logger as the error object; the binary has no such
object to give, so it answers the 500 as usual and writes its own line instead (a [known
difference](diagnostics.md#known-differences)).

### Application middleware, helmet and cookie-parser (M15)

`app.use([path, ]fn)` (also on the Express instance) is LIR `BootCall::Use { mounts,
params }`, which mounts runtime `dispatch::Stage::Use` with `Middleware::App` (a function
of the application), `Headers` (helmet) or `Cookies` (cookie-parser). The function runs as
translated code with Express's objects:

- **One request object.** One `Request::express` per request, made when the first
  middleware runs, is the middleware's `req` and `res`, and the route's request adopts it
  (`Request::adopt`): the same JavaScript object, so what middleware sets (`req.user`,
  `req.tag`) is there for `@Req()` and guards, and `req.body` follows the parsers. Under a
  mount path, `req.url` is relative to it, as router 2's `trimPrefix` makes it.
- **Headers for every later reply.** What middleware sets or removes is the starting point
  of every reply after it: the route's, Nest's 404 and error replies, static files, CORS
  preflights (`settings::base_scope`, read by `init_headers()`; a pending reply's closure
  enters the scope again).
- **`next()` must be the last thing the function does.** `next()` is `BootCall::Next`,
  recorded in a thread-local slot that the stage loop reads when the function returns.
  Express runs the rest of the stack inside `next()`, so code after it would run after the
  route; the frontend accepts `next()` only in tail position (`isTail`) and refuses the
  rest. Rejected: suspending the function at `next()` and resuming it when the stack
  returns, which the VM and the native backend would both need for one form the corpus
  barely writes. `next(new X())` compiles to `try { throw new X() } catch (e) { next(e) }`,
  so the error is exactly what `throw` makes; a throw or a rejected promise is `next(err)`,
  as router 2's `Layer` treats it.
- **helmet is run when the application is built.** helmet 8 with options known at build
  is a pure function of its options: its middleware sets and removes the same headers on
  every request. The frontend runs the helmet the application installed, with those
  options, on a fake `res` that records `setHeader`/`removeHeader` and a `Proxy` `req`
  that flags any read (which would make the result depend on the request, and is refused);
  the runtime replays the recorded changes (`BootCall::Helmet { headers }`). That is exact
  by construction and follows the installed release. Rejected: porting helmet's
  middlewares (a reimplementation to keep in step with every release, for headers whose
  values are constants anyway), and running JavaScript at request time (the binary has no
  JavaScript engine; see the [JS-interop spike](design/js-interop-spike.md)).
- **cookie-parser is ported.** Its result depends on each request's `Cookie` header, so
  it cannot be recorded: `packages/cookie_parser.rs` ports cookie 0.7.2's `parse`,
  cookie-signature 1.0's HMAC-SHA256 and the `j:` JSON cookies, and
  `runtime/tests/cookie_parser.rs` compares it with Node's cookie-parser on 4,000
  generated headers with both secret forms.
- **Middleware of other packages** is refused, each with its reason: compression (its
  bytes come from Node's zlib, and comparing them decompressed would change the
  difftest's normalization, which is the owner's call), express-rate-limit (counters and
  `RateLimit-*` headers across requests), morgan, pino-http and nestjs-pino.

### Fastify, the other HTTP adapter (M23)

An application made with `new FastifyAdapter()` runs on the runtime's `fastify` module, a
sibling of the Express path, not a set of conditions in it. The IR and the LIR carry
`bootstrap.fastify` (the installed Fastify's switches, absent on Express), and the server
chooses once, in `server.rs`'s `Adapter`: `Adapter::Express` goes to `dispatch::start`
with the layers and stages as before, `Adapter::Fastify` to `fastify::Service`, which owns
what the framework decides (`fastify/router.rs`, `body.rs`, `query.rs`, `reply.rs`,
`listen.rs`) and calls the same route handlers. What is Nest's is shared: the pipeline,
the exceptions' bodies, the logger, the container.

`app.useStaticAssets()` and `app.setViewEngine()` register on a `fastify::Setup` that the
bootstrap fills before it listens. A static mount is a **route** (`router.rs`'s
`on_prefix`, find-my-way's wildcard, tried last at its place), not a layer in front of the
router as on Express, and `fastify/files.rs` ports @fastify/static with @fastify/send:
it shares `stat`, ETags and the mime-types table with Express's `send`, and has its own
path checks, conditions, ranges and the extensions whose type differs
(`mime_table.rs`, generated). `fastify/views.rs` is @fastify/view: M22's template parser
and renderer with `Template::render_direct`, Handlebars' default property access, and the
plugin's LRU cache in production. In the frontend both are
`lib/packages/fastify-plugins.mjs`; the version floors are measured
([diagnostics.md](diagnostics.md#applications-on-fastify)). The tests compare the ports
with the installed packages: `runtime/tests/fastify.rs`, `fastify_static.rs`, `hbs.rs`.

In the frontend, `readAdapter()` of `lib/fastify.mjs` finds the adapter before anything
else is read, since it decides what `request` is, which packages are supported and
whether Express must be installed; `onFastify()` answers it elsewhere. The floor, 12.6.2,
is measured: every release from 12.0.0 to 12.7.6 was probed over raw sockets.

## Guards, interceptors and pipes

A route runs Nest's `RouterExecutionContext.create()` callback, step for step, in
`pipeline::run`:

1. **Guards** (`createGuardsFn`): global (`useGlobalGuards`, then `APP_GUARD` providers),
   then the controller's `@UseGuards`, then the method's, one after another
   (`GuardsConsumer.tryActivate`). A `false` result stops the loop; anything else is
   awaited (a promise; `lastValueFrom` for an Observable) before the next guard. A falsy
   result is `ForbiddenException('Forbidden resource')`, a 403; a throw is that
   exception.
2. **Interceptors** (`InterceptorsConsumer.intercept`), in the same global, class,
   method order: each `intercept(context, next)` runs its code up to `next.handle()`,
   then the inner levels run; the operators of the innermost interceptor see the
   handler's value first, so the "after" work runs innermost first.
3. **Pipes**, inside the innermost `next.handle()`: for each decorated parameter, the
   global pipes, then the controller's `@UsePipes`, the method's, then the parameter's
   own, each `await`ed in turn (`PipesConsumer`). All parameters go through one
   `Promise.all`, so their pipes interleave at `await`s as in Node, and the first
   rejection wins.
4. The **handler**, whose result (a value, a promise or an Observable) the innermost
   level emits.

The runtime does not just call these in order: every `async` function and every `await`
of Nest's own code on this path is reproduced on the microtask queue (`js::async_fn`,
`js::await_value`), so a guard or pipe that awaits interleaves with the others exactly as
in Node. `difftest/apps/pipeline` records the order through a trace service and compares
it with real Nest.

Enhancers named by class (`@UseGuards(RolesGuard)`, `APP_GUARD` with `useClass`) are
instances the container creates with their dependencies (`di::Role::Enhancer` and
`Role::Injectable`, as Nest keeps them apart from the module's providers): an
`APP_GUARD` of `CoreModule` resolves its dependencies from `CoreModule`, and each
`@UseGuards(X)` site gets the instance of the controller's module. `new X()` instances
are created once at startup. `Reflector` is a built-in dependency (`Dep::Builtin`) that
reads the metadata the frontend recorded from `@SetMetadata`, `Reflector.createDecorator()`
decorators and `SetMetadata` helpers.

### The Observable

Interceptors are the only place an RxJS Observable appears, and the frontend allows one
only as `intercept()`'s return value: `next.handle()` or `next.handle().pipe(...)` with
`map` and `tap`. In Nest that stream is always cold and single-valued (`from(promise)`
of the handler's result, then `mergeAll`), so `js/rx.rs` models it as a function that
subscribes and returns a promise of the one value. `map` and `tap` add their callback
to that promise's settlement, at the same microtask as RxJS calls them, and an error
skips them as it skips RxJS's `next` callbacks. Other operators (`catchError`,
`timeout`, `switchMap`, ...), subscribing by hand, `of()`/`from()` and storing an
Observable fail the build with `NU0004`: they would need a real scheduler (timers) or
multi-value streams, which this model does not have.

### ValidationPipe

`validation.rs` reproduces `ValidationPipe.transform` of `@nestjs/common` 12 with
class-transformer 0.5 and class-validator 0.15, including its awaits (so that a
validation error and another parameter's error race as in Node): the metatype check
(primitives pass through, or are converted with `transform: true` like
`transformPrimitive`), `__proto__`/`constructor` stripping, `plainToInstance` (a copy
of the plain value; the DTO has no initializers or `@Type`s, which the frontend
checks), whitelisting, the rules in class-validator's order (properties in declaration
order, each property's decorators bottom up, `IsOptional` skipping `null`/`undefined`),
the 400 body from `flattenValidationErrors` and `disableErrorMessages`, and
`classToPlain` of the result when no `transform` is set.

### Standard Schema: zod and valibot (M21)

Nest 12's `StandardSchemaValidationPipe` and `StandardSchemaSerializerInterceptor` take
any library that implements [Standard Schema](https://standardschema.dev): the pipe calls
`schema['~standard'].validate(value)` on a parameter whose decorator names a `schema`
(`@Body({ schema })`, `@Query`, `@Param`), the interceptor on the handler's value with the
`schema` of `@SerializeOptions()` (handler, then class) or its own. The schema is a value
the library builds at run time, so the work splits in three:

- **The frontend reads each schema at build time** (`frontend/lib/standard-schema.mjs`,
  `packages/zod.mjs`, `packages/valibot.mjs`) from the initializer of the top-level `const`
  the option names, as a static tree (IR/LIR `Program.schemas`, referred to by index from
  `Param.schema` and `Enhancer::StandardSchemaSerializer`). Only the builders and methods
  each package module knows are read (zod's `z.object/string/number/boolean/array/enum/
  literal` with `.int()`, `.min(n)`, `.max(n)`, `.optional()`, `.nullable()`; valibot's
  `v.object/string/number` and `v.pipe(schema, v.transform(arrow))`), and anything else in
  a schema is a located `NU0010` at the call. A valibot `transform`'s arrow is application
  code: it is compiled like a top-level function (`compileSchemaTransform`), and the
  runtime calls it as a `js::Function` (the VM's `invoke`, or the native `function_<id>`).
- **The runtime validates with the libraries' own semantics** (`standard_schema.rs`, with
  `packages/zod.rs` and `packages/valibot.rs`): the issue order, every issue reported, zod's
  `en` messages (`received NaN`, `Too big: expected int to be <=9007199254740991`, lengths
  in code points), valibot's `_stringify` of the received value, its `Invalid key` for an
  absent entry, an array taken as an object, a pipe stopping before a transform after an
  issue, the new objects both build (unknown keys stripped). Nest's part is ported from
  `@nestjs/common` 12: `stripProtoKeys` (shared with `ValidationPipe`), `formatIssueMessages`
  (`path.join('.')` with an object segment printed by its `key`, cut at
  `maxErrorMessagesLength` characters with `Further validation errors were omitted`), the
  `HttpErrorByCode[errorHttpStatusCode]` exception, the `transform` option, and the
  interceptor's `Serialization failed: ...` `Error` (a 500 and Nest's log line), arrays item
  by item, falsy values and non-objects passed through.
- **Releases.** What changed in 12.x is three switches of the `releases` record:
  `schemaPathKeys` (common 12.1.0; before, `String(segment)` printed valibot's path items as
  `[object Object]`), `schemaMessagesCut` (12.5.0; before, no `maxErrorMessagesLength`) and
  `schemaItemsInTurn` (12.7.0; before, an array's items went through `Promise.all`, so every
  item's transform ran, and the serializer's messages were not cut). Two other changes need
  no switch: `getAll` key by key (12.2.0) gives the same schema as `getAllAndOverride` because
  only `{ schema }` options are accepted, and the streaming-body pass-through (12.4.2) has
  nothing to pass, since no handler of the subset returns a stream or a `StreamableFile`.

Why a static tree: zod's and valibot's builders are pure and their schemas immutable once
built, so the tree read from the initializer is the schema Node validates with; the global
settings that would change every schema's answers (`z.config()`, valibot's
`setGlobalConfig()` and `set*Message()`) are refused wherever they are. Rejected:
**compiling zod and valibot as application code** (both are thousands of lines of
JavaScript that use classes, closures and prototypes the language subset does not have,
and M16's spike measured ~12% of npm functions compiling); **running them in an embedded
JavaScript engine** (the engine-js spike was a no-go: +1.2 MB and a second runtime for two
libraries); **a generic Standard Schema bridge** that calls the library at run time (the
same engine problem). The cost of the chosen shape is that every builder is a port checked
against the package: `runtime/tests/zod.rs` and `valibot.rs` generate schemas and values
and compare the result and Nest's messages with the real packages in Node.

### Server-side views (M22)

`@Render('name')` hands the handler's value to `res.render()`, so three programs decide the
answer: Nest (which value, which release copies it), Express (`lib/view.js`'s lookup, the
`view cache` setting, `res.send()` of the HTML) and hbs on Handlebars (the layout, the
template). Each has its place:

- **The build reads the settings and checks the templates.** `app.setBaseViewsDir()` and
  `app.setViewEngine('hbs')` are bootstrap calls like `app.useStaticAssets()`
  (`BootCall::Views`, `BootCall::ViewEngine`), `@Render()` a field of the route (IR 35 /
  LIR 30). `frontend/lib/packages/hbs.mjs` then looks up each view a route names, and
  `layout.hbs`, and walks the syntax tree of the application's own handlebars: what the port
  does not render is a located `NU0010` in the `.hbs` file.
- **The runtime reads the files on every request**, as hbs does, and once under
  `NODE_ENV=production` (`views.rs` for Express's half, `packages/hbs/` for hbs's).
  `template.rs` ports Handlebars 4.7's lexer, the productions of the subset and its
  whitespace control. A template changed since the build to something outside the subset
  answers a 500 with the file and line in the log, never other HTML.
- **Prototypes.** hbs lets templates read inherited members, and Handlebars calls a function
  it finds. A name a built-in prototype has (`{{list.map}}`) is therefore a refusal at run
  time, not an empty string.
- **Releases.** Three switches. `renderCopies` (platform-express 12.5.0): before it,
  `res.render()` leaves `_locals` on the object the handler returned. `toHtmlChecked`
  (handlebars 4.7.10) and `viewSettingsChecked` (hbs 4.4.0) follow the copies Express loads.

Rejected: **embedding the templates in the binary**. It would need no views directory at run
time and no parser in the runtime, but Node reads the files as they are when the request
comes, so an edited view would silently answer the old HTML; static files are read at run
time for the same reason. **Compiling templates to LIR at build time** fails for the same
reason, and would have saved little: the port adds 34,048 bytes to the engine. **Refusing
every view the build cannot find** was rejected because Nest answers those routes with a 500
and starts normally. The cost of the chosen shape is two readers of the subset, the build's
and the runtime's; `runtime/tests/hbs.rs` compares both with each other and with Handlebars
on the same generated templates.

## Dependency injection

### The core is a runtime container

`crates/nest-ultrafast-runtime/src/di.rs` is the container. A translated app describes
itself to it as a `di::Graph`: its modules (root first) with their `imports`,
`providers`, `controllers` and `exports` entries, and its classes with their constructor
tokens. That is the same information Nest reads from `@Module()` metadata and
`design:paramtypes`, and nothing more. The container then does what
`NestFactory.create()` does:

1. **Scan** (`Graph::plan`). The modules reachable from the root in Nest's container
   order: depth first, imports in array order, every module once. An `undefined`
   import or entry and an export the module neither provides nor imports are Nest's
   `UndefinedModuleException`, `UndefinedModuleEntryException` and
   `UnknownExportException`.
2. **Resolve.** Every provider and controller of every scanned module gets its
   constructor arguments by token, with `Injector.lookupComponent`'s rules: the module's
   own providers first; then its imports in order, depth first, with one visited set for
   the whole search, looking below the first level only through modules that the
   importing module re-exports; the first module that both exports and provides the
   token wins. A class cannot inject itself. A token that is not found is Nest's
   `UnknownDependenciesException`; an `undefined` token is its
   `UndefinedDependencyException`. Providers are singletons per declaring module: a
   class listed in two modules' `providers` has two instances (the `di` difftest app
   checks this with a counter).
3. **Instantiate** (`Container::start`). Dependencies first, then `onModuleInit` and
   then `onApplicationBootstrap` in Nest's order: global modules first, then modules by
   distance from the root (the longest import path, as Nest's `TopologyTree` computes
   it), deepest first, ties in container order; within a module by hierarchy level (a class without
   dependencies is level 1, every other class one above its deepest dependency),
   controllers before providers within a level.

The generated code only removes boilerplate. For each class it emits a struct, a
factory (`__new`: take the planned dependencies, evaluate the field initializers in
declaration order), a `__dispatch` that calls its methods by name, and adapters for the
hooks it defines; for each `useValue` a closure that evaluates it once, and for each
`useFactory` a closure over its body. Tokens, visibility, instance identity and order
are decided in the container. That was the design decision for M2, taken with what
comes next in mind: dynamic modules (`forRoot()`) are values computed at startup,
request and transient scopes create instances while the app runs, and
`ModuleRef.get()`/`resolve()` look tokens up at run time. All of them extend a runtime
container; none of them would fit a wiring that codegen had baked into `main`. M4 added
the first of them without changing that split.

The costs: every start runs the resolution again (it is not timed separately; the
[benchmark](benchmarks.md) measures startup as a whole: in its current run on PostgreSQL
([2026-12-17-374c06a-db](../bench/results/2026-12-17-374c06a-db.md), Apple M5) an engine
binary was ready 18 to 19 ms after spawn and a native one 14 to 17 ms, the first database
read included; the earlier run without a database is in
[history/measurements.md](history/measurements.md#the-2026-12-13-benchmark-without-a-database)).
Instances are stored as
`Arc<dyn Any + Send + Sync>` and downcast once, when the instance that depends on them
is built; after that a call such as `this.cats.findOne(id)` is a plain Rust method call
on an `Arc<CatsService>`.

### The same container checks the build

Nest only finds bad wiring when the app starts. nest-ultrafast finds it at build time
without a second implementation: `crates/nest-ultrafast-translate` links the runtime
crate and runs the same `Graph::plan` on the graph it builds from the IR
(`wiring.rs`). Each `WiringError` renders Nest's exact message
(`@nestjs/core/errors/messages.js` of Nest 12.6.3), split into the diagnostic's message
(the first paragraph) and its help (the potential solutions), at the source location of
the entry or parameter it is about. `node difftest/wiring.mjs` starts real Nest on each
fixture in `crates/nest-ultrafast-cli/tests/fixtures/wiring` and checks that the build
reports the same text. Because the plan is deterministic, a graph that passed the build
also passes `Container::start`; the binary still reports a failure on stderr and exits
with status 1, as Nest's process does, if a lifecycle hook throws.

Circular wiring is the one case where Nest's error depends on JavaScript rather than
on Nest: two providers that inject each other from two files can never both be
defined when their decorators run, so one of them sees `undefined` and Nest reports an
undefined dependency for the class whose file loaded second; in an ES module, or with
both classes in one file, Node throws a `ReferenceError` before Nest runs at all. The
frontend's load-order model reproduces which one, and the container's own
`CircularDependencyException` is only a guard.

### Tokens and custom providers (M4)

A token is a class, a string or a symbol (`di::Token`). A module's providers are a map
from token to provider, as in Nest: a class listed by itself (its own token), or
`{ provide, useClass | useValue | useFactory | useExisting }`. The last provider of a
token wins and keeps the first one's position (`Map.set`). Each kind is resolved the way
Nest's `Module.addCustomProvider` registers it:

- **`useClass`**: an instance of the class, with the class's dependencies, under the
  provider's token. A class cannot inject its own token (`lookupComponent`'s check is
  against the wrapper's token, so `{ provide: A, useClass: B }` where `B` injects `A`
  fails as in Nest).
- **`useValue`**: the value, evaluated once at startup and shared by reference: every
  injection of the token gets the same object, and a write through one is seen by all
  (the `providers` difftest app checks this). Its hierarchy level is 0, as a resolved
  `InstanceWrapper` has.
- **`useFactory`**: the function called with its `inject` tokens resolved in the
  declaring module (`{ token, optional: true }` gives `undefined` when nothing provides
  it), its result awaited (`instance = await factory(...)`): an `async` factory runs on
  the microtask queue at startup, like the async lifecycle hooks.
- **`useExisting`**: an alias. Nest registers it as a factory over `[existing]` and hands
  out the provider it stands for (`getAliasedWrapper`), so injecting the alias or the
  original gives the same instance; the container resolves the alias to that instance
  and plans nothing of its own for it.
- **`@Optional()`**: a dependency nothing provides is `undefined` instead of an error.
- **`@Inject()` properties** are resolved after the constructor's parameters (Nest's
  `resolveProperties` runs in the constructor callback) and set on the instance; an
  unresolvable one gets Nest's property message ("the "x" property is available in the
  current context").

Startup errors keep Nest's wording for every token kind: a string is quoted where Nest
quotes it (`argument "CONFIG" at index [0]`, `(?, NAME)`), a symbol is `Symbol(desc)`,
and a factory or alias is named by its token (`dependencies of the GREETING`).

### How a class holds a dependency: static, dynamic, value

In M2 every dependency was a class, and `this.cats.findOne()` was a Rust method call on
an `Arc<CatsService>`. With custom providers the token decides what an instance gets,
and the TypeScript type only says what the code expects. The build therefore looks at
the plan: for each class and each dependency, what every planned instance of the class
actually gets (`wiring::Shape`):

- **static**: always an instance of the class the declared type names (the M2 case, and
  `useClass` of that same class). The field is `Arc<T>` and calls stay static.
- **dynamic**: an instance of another class (`{ provide: LoggerService, useClass:
  LoudLogger }`), an interface type with methods, or `undefined` from `@Optional()`. The
  field is a `di::Injected` and `this.logger.log(x)` becomes `di::call(&this.d_logger,
  "log", "this.logger.log", args)`: the generated `__dispatch` of the class the
  container actually built calls the method by name. A method the class lacks is V8's
  `TypeError: this.logger.log is not a function` (Nest answers 500), and a call on
  `undefined` is `Cannot read properties of undefined (reading 'log')`, as in Node.
- **value**: a value (`useValue`, `useFactory`, or `undefined`). It is a field slot
  (`Field`), so `this.config.retries++` and `this.events.push(...)` work on the shared
  JavaScript object like any other field.

Dispatch is by name rather than through a Rust trait because the instance's class is
only known per planned instance: one class can get `CatsService` in one module and
`MockCats` in another, and an interface-typed dependency has no Rust type at all. The
cost is one string match per call on a dynamic dependency; static ones are unchanged.
What the code cannot use is a located `NU0005` at build time instead of a runtime
surprise: a value where the code calls methods (`useValue: mockService` for a class
type), or an instance where it reads a value (also a factory parameter it reads as a
value).

**Factories that take class instances** (M11, IR 18 / LIR 12). `useFactory: (config:
ConfigService) => ({ secret: config.get('JWT_SECRET') })` with `inject: [ConfigService]`
is the commonest way real apps configure a package module, and it is the same rule as a
constructor's: a factory parameter whose declared type is a class is an injected local
whose methods are called by name. The frontend compiles `config.get(...)` as a call on a
local receiver (IR `Receiver::Local`, the function's `objects` list); LIR has
`Op::CallValue`; at run time the container hands the factory the instance itself
(`ClassRef::Injected`, where it passed `undefined` before) and `di::call_value` dispatches
by name, with V8's `TypeError`s for `undefined`, `null` and other values. The wiring check
compares each `objects` entry with what `inject` gives and keeps `NU0005` both ways (an
instance for a parameter read as a value, a value for one whose methods are called).
Application `{ provide, inject, useFactory }` providers and package readers
(`JwtModule.registerAsync()` uses `context.factoryProvider()`) share the reader in
`collect.mjs`, so both get it. Rejected: evaluating `config.get()` at build time (the
value comes from the environment the binary starts in).

### Dynamic and global modules

A dynamic module of the application is a module of its own per call
(`ByReferenceModuleOpaqueKeyFactory`, Nest's default since 11: `X.register(a)` and
`X.register(b)` are two modules, the same `const m = X.register()` used twice is one).
Its metadata is the class's `@Module()` metadata followed by the returned object's; its
`exports` may name the module class, which matches any module of that class (Nest
compares `metatype`). Nest inserts a dynamic module's own `imports` into the container
together with it (`addDynamicModules`), before the scan goes deeper, which changes the
container order (and so route registration and hook ties); `Graph::insert` reproduces
that, level by level. The method's arguments are evaluated once at startup; the
providers' values and factories read them as locals, so two registrations carry their
own options (the `providers` app's `CounterModule` counts from 100 for users and from 1
in steps of 5 for orders).

`@Global()` and `global: true` make a module global: after the scan, Nest appends every
global module to every other module's imports (`bindGlobalScope`), so its exports are
visible everywhere without an import, after the module's own imports. A global
module's distance is `Number.MAX_VALUE`, so its lifecycle hooks run first.

Not supported yet, each with a located diagnostic: `forwardRef()`, `ConfigurableModuleBuilder`,
dynamic modules of packages without support (`TypeOrmModule.forRoot()`; see
[Packages](#packages)), async dynamic modules
(`forRootAsync()` of the application), spread elements in metadata arrays, and scopes.
Factories that take class instances are supported since M11
([above](#how-a-class-holds-a-dependency-static-dynamic-value)).

### State and concurrency

A service keeps its state in its fields (`di::Field`, one slot per class field) and in
the arrays and objects they hold. Those values behave as in JavaScript: an array is
shared by reference (`Arc<Shared<Vec<Value>>>`), `push` and property assignment mutate
it in place, and two requests that read the same array see the same changes.

Node runs every handler on one thread, and code without real asynchronous work runs
from the handler's first line to `res.json` without any other request's code in between.
Two concurrent `POST /cats` requests therefore never interleave inside
`this.cats.push(...)` or `this.nextId++`. nest-ultrafast keeps that guarantee with the
realm lock (`realm.rs`): the dispatcher holds it from the pipes to the serialization of
the reply, and the container holds it while the hooks run. HTTP parsing, body parsing,
routing and writing the response run in parallel on the tokio runtime. A unit test in
`dispatch.rs` runs a read-modify-write that yields in the middle from eight threads and
checks that no update is lost (it fails without the lock).

### Promises and await

Since M3 an `await` is a real suspension. `crates/nest-ultrafast-runtime/src/js/promise.rs`
implements promises with the ECMAScript job order: a promise is pending with a list of
reactions or settled; settling it queues one job per reaction on the microtask queue;
`await v` subscribes to `PromiseResolve(v)` and resumes in a job of its own, even when
`v` is already settled; an async function runs synchronously up to its first `await`
and returns its promise; returning a promise from it adopts that promise two jobs later
(`NewPromiseResolveThenableJob`); `Promise.all` resolves each item and subscribes in
array order. A translated async method is a Rust `async` block, and the microtask
queue is its only executor: an `await` returns `Pending` once, and the job of the
awaited promise's reaction polls the block again. A rejection is the thrown value
itself, so an awaited rejection propagates with `?` like a synchronous throw, and a
rejection of the handler's promise reaches Nest's exception filter as one.

Inside one request this order is observable, and it matches Node: three async calls in
`Promise.all` interleave at each `await` (`a1 b1 c1 a2 b2 c2 ...`), a read-await-write
in two of them loses an update exactly as in Node, and `return promise` settles two jobs
later than `return await promise`. The `async` difftest app checks all of these against
real Nest, and `js/promise.rs` has unit tests for the job counts.

### The realm lock and await

The design question is where other requests may run. Node runs each event-loop callback
(here: the end of a request, which starts Nest's pipeline) and then drains the microtask
queue, all `await` continuations included, before it runs the next callback. Nothing a
translated handler awaits waits for I/O, so everything it causes settles inside that
one callback, and a request on another connection can only start once the queue is
empty. Measured on Nest 12.6.3 (Node 22 and 26) with 40 to 60 concurrent connections
each sending `POST` to a handler that reads a field, awaits twice and writes it back:
no update is lost, every request sees the previous one's write.

So the realm lock is held for one such callback: the dispatcher takes it, calls the
handler, runs the microtask queue until it is empty (`js::run_microtasks`), takes the
settled value of the handler's promise and serializes the reply, then releases it.
Per-call atomicity therefore holds across `await`s, not only between them, which is
what Node does for this code. The lock is not released at an `await`: doing that would
let another request's handler run between two settled awaits, which Node never does
and which would lose updates Node does not lose. The concurrency test in `dispatch.rs`
(eight threads, a read-await-await-write handler, no lost update; it fails without the
lock) and the `concurrent` case of the `async` difftest app (40 simultaneous requests
compared with Nest) check this. Lifecycle hooks follow the same rule: Nest calls the
hooks of one module's hierarchy level one after another and awaits them together
(`await Promise.all(...)`), so the container calls a group's hooks, drains the queue,
then checks every result before the next group, and async hooks of one group
interleave as they do in Nest.

Two consequences are recorded, not hidden:

- **Pipelined requests.** When several requests arrive in one TCP read on one
  connection (HTTP/1.1 pipelining), Node's HTTP parser starts all their handlers in the
  same callback, and their awaits interleave: ten pipelined read-await-write `POST`s to
  Nest all read the same value. hyper serves a connection's pipelined requests one after
  another, so nest-ultrafast does not interleave them. Browsers do not pipeline; this is
  listed in [diagnostics.md](diagnostics.md#known-differences).
- **Real I/O.** When translated code waits for real I/O, the lock is released while it
  is pending, where Node's event loop would run other callbacks. Not at every `await`.
  Timers are the first such wait ([Timers](#timers)); a database or `fetch` would be
  next.

### Timers

Since IR v9 the core translates `new Promise((resolve) => setTimeout(resolve, ms))` (the
20-cache sample's delay) and, until M17b, nothing else of `setTimeout` or `new Promise`
(`crates/nest-ultrafast-runtime/src/js/timers.rs`; the timer globals with callbacks since
M17b, [below](#nodes-timer-globals-m17b)). The delay follows Node's rules
(`after * 1`; anything outside 1 to 2^31 - 1 is 1 ms), due timers fire in expiry order
and then creation order, and each fired timer is one event-loop callback: a driver
thread takes the realm lock, resolves the promise and drains the microtask queue. A
handler waiting for a timer does not hold the lock: the dispatcher waits for its promise
outside the realm, so other requests run meanwhile, as on Node's event loop (a request
that arrives during the wait can change what the waiting handler reads after it), and
the reply goes out from the timer's callback, with the headers set while the pipeline
ran.

Since M17 the same module has **callback timers** for package support:
`setTimeout(callback, ms)`, `setInterval(callback, ms)`, `clearTimeout()`/`clearInterval()`
and `unref()`, which @nestjs/schedule's jobs run on ([below](#nestjsschedule-m17)).
Until M17b application code could not call them (only the promise form above). They follow
`lib/internal/timers.js` too: an interval is due again `repeat` after the moment its list
was processed, its id stays the same (so clearing it inside its own callback stops it),
an `unref()`ed timer keeps nothing waiting, and a callback runs under no request (its
`Logger` lines carry no request scope). The driver thread now parks on the tokio
runtime's timer (kqueue on macOS, epoll on Linux) instead of a condition variable: a
condvar's timed wait was coalesced by about 60 ms on macOS, so a 30 ms interval ticked at
the wrong times next to Node.

A promise is never left unobserved: the frontend only lets promises be awaited,
returned or combined, so a rejection always has a handler, as in the Node app (which
would otherwise crash). Two exceptions since M17b keep that true: cron's `job.stop()` and
`job.fireOnTick()` may stand alone because their promises never reject, and the promise an
`async` timer callback returns is watched by the runtime, which ends the process as Node
does when it rejects (below). A handler promise that is still pending after the queue ran dry
cannot be built from the supported subset; the dispatcher would answer it with a logged
500.

### Node's timer globals (M17b)

`setTimeout(callback, ms)`, `setInterval(callback, ms)`, `clearTimeout()`, `clearInterval()`
and the `Timeout` they return are built-ins of the core (IR 32 / LIR 27, no new op). The
frontend resolves the globals by their declaration, not their name (`builtins.mjs`
`isTimersGlobal`: `@types/node` up to 24.x declares them in `declare module "timers" {
global { ... } }`, 25.x and 26.x in the top-level `declare global` of
`web-globals/timers.d.ts`; an application's own `function setTimeout` stays application
code), and `handler.mjs` `timerCall` compiles the callback with the existing
`functionValue` (next section) into an IR `builtin` call whose argument is a `function`:
lowering, the VM and native codegen already had `Op::Function` and `Op::Builtin`.

The runtime's `Timeout` (`js/timers.rs`) keeps Node 26's state and changes it at the same
steps as `lib/timers.js`: `_onTimeout`, `_idleTimeout` (-1 once unenrolled), `_repeat`,
`[kRefed]` and `_destroyed`, unenrolled by a clear, re-inserted by `refresh()`
(`insertGuarded`), fired by `listOnTimeout` (an interval re-armed `repeat` after the loop's
clock read before its callback, at the end of its delay's list; a fired timeout destroyed but
keeping its callback, so `refresh()` runs it again;
cleared inside its callback, dropped). `hasRef()` stays what `ref()`/`unref()` last set, also
after a clear or a fire (probed on Node 22.24.0 and 26.15.0). Keep-alive counts a queued
`Timeout` only while it is ref'd. The delay is coerced as Node 26's `Timeout` constructor
does, with its three warnings, and the timer waits it truncated to whole milliseconds, as
`insert()` does (`MathTrunc(msecs)`; the `delay` form and package timers too). A timer starts
at the loop's clock in whole milliseconds (`getLibuvNow()`, `loop_now`), and each delay keeps
a first-in first-out list whose first timer fires before the rest (`next`), so a timer an
interval's callback makes fires before the interval's next tick, as in Node.

A throw from a timer callback is an uncaught exception (decision D3 of M17b: refusing a
callback that can throw is undecidable). A synchronous one is printed at once and ends the
process (`boot::exit(1)`; no microtask and no later timer runs); the promise of an `async`
callback is watched (`promise::unhandled`) and reported once the microtask queue is empty,
Node's `processPromiseRejections`. `boot::exit` also signals a `watch` channel: the server's
accept loop returns the status at once (no hooks, no close, as Node exits on the spot), and a
statement-form bootstrap re-checks `exiting()` after the server stopped. What is printed is
Node's report without its source block and frames ([diagnostics.md](diagnostics.md#known-differences)).

### Functions that outlive their call (M17b)

M14 made an arrow function a value for Prisma's `$transaction` (below, *Function values
passed to package code*); M17b gives the same values to the timers and to cron's jobs, which
call them long after the function that made them returned. A function value runs on a copy
of the variables it reads, taken when it is made: the VM runs each call on a copy of the
slots, native code a `move` closure over copies. That is exactly what JavaScript shows when
the copied variables never change after the function is made, so the frontend allows a
function value to read only variables its enclosing function never assigns again
(constants, parameters, `for...of` constants, whose binding is per iteration in V8 too) and
to assign none of them; `this` and its fields are shared, as in V8 (`this.count += 1` in a
callback is seen by the next request). M17b adds one rule the snapshot needs: a variable the
function reads before its own declaration has a value (`const t = setInterval(() =>
clearInterval(t), 100)`, daily-hot-api's `task.job === job`), or one declared after the
function is made, is refused (`handler.mjs` `capturedTooEarly`), since the copy
would hold nothing where V8 reads the variable when the function runs; the message says to
keep the value in a field instead.

Rejected: **boxed shared slots** for captured variables, exact JavaScript sharing, but a
change of the VM's and the native code's frame model across every closure kind, for one
corpus site (daily-hot-api) that a field already expresses; **a new op** for stored
callbacks, when `Op::Function` already carried a closure in both backends; **refusing every
callback that touches a local**, which would have refused most of the 98 corpus timer sites
(they read `this`, parameters and loop constants). Still refused: a function value passed
through the application's data or called as a property (`task.run()`), callbacks given as a
name or a local function `const`, and `setTimeout` arguments after the delay.

### Server-sent events (M20)

Sample `28-sse` returns `interval(1000).pipe(map(...))` from an `@Sse()` route, and Nest
streams what the Observable emits through `RouterResponseController.sse()` and its
`SseStream`. RxJS is a package, so the rule was to reproduce a closed subset or refuse:
the 17 `@Sse` sites of the real-app corpus (10 apps) use Subjects, `new Observable()` and
`merge` that a subset would not reach, while the sample needs `interval` and `map`. The
subset is what the sample uses plus what is cheap on the same machinery: `interval(ms)`,
`timer(ms)`, `of(...values)`, `from(value)` and `EMPTY`, through `map`, `filter`, `take`
and `tap`.

*Build side.* `collect.mjs` reads `@Sse(path)` as a GET route marked `sse` (IR `Route.sse`,
LIR `ResponseMode::Sse`); its handler compiles with `returnsObservable`, so the value of
its top-level `return` may be an Observable, and `handler.mjs` `rxSource` reads the RxJS
sources into IR `rxSource` (LIR `Op::RxSource`); `rxOperator` takes `filter` and `take`
too where the function is an `@Sse()` handler (`Op::RxPipe` pops one count per `take`;
an operator's closure is optional in the LIR for that). An `intercept()` keeps `map` and
`tap` only, as its Observable emits one value. Interceptors on an `@Sse()` route are
refused: Nest wraps the handler's Observable in the chain's, which the one-value model of
the interceptors cannot hold.

*Run side.* `js/rx.rs` gains `Stream`, a cold source with its operators, subscribed only by
`sse.rs`: `of`/`from` emit while subscribing, `interval`/`timer` run on one M17b timer per
subscription (`timers::callback`), `take(n)` completes after its n-th value and `take(0)`
subscribes nothing, and closing the subscription clears the timer. `pipeline.rs` passes a
`Stream` through where it would take `lastValueFrom` of an interceptor's Observable.
`dispatch.rs` hands an `@Sse()` route's settled result to `sse::start`, which follows
Nest's code path by path: subscribe, then a 0 ms timer that commits the headers; the
headers (`writeHead` of `getHeaders()` under their lower-case names, which hyper's
`title_case_headers` writes in title case on the wire, with Nest's six over
them, then Node's `Date` and `Transfer-Encoding`), the first `\n`; `concatMapWrites` with
the message on a copy; `catchError` (the exception filter's reply before the headers, an
`error` event and `RouterResponseController`'s log line after them); completion; HEAD;
and the client's close (a watcher on the body channel: when hyper drops the body, the
subscription closes). The server's body type became `Body` (`server.rs`): a full body, the
event stream's chunks as an unbounded channel, or a HEAD response's nothing.

*Chunks as Node sends them.* Node corks the socket at a write and uncorks it on the next
tick, so what Nest writes in one stretch is one chunk: the first `\n` with a synchronous
producer's first event, an `error` event with the event before it. `sse.rs` queues the
bytes written since the first one and sends them from a microtask queued at that first
write, ahead of the write's own continuation, as Node's tick queue runs the uncork before
the write callback (the transcripts in `difftest/apps/sse` agree chunk for chunk at
12.6.3 and at six releases from 12.0.1 to 12.7.6). That merging is
[nodejs/node#64987](https://github.com/nodejs/node/pull/64987) ("http: coalesce chunked writes during
auto-corking", in 26.9.0 and 24.22.0); older releases (every 22.x and 25.x, 24 before
24.22.0, 26 before 26.9.0) send the same bytes with each write as a chunk of its own. The
binary follows the newer releases, the oracles of the local gates and of the drift job, and
the difftest compares boundaries only under them (a known difference,
[diagnostics.md](diagnostics.md#known-differences)).

*Releases.* The event stream changed in `@nestjs/core` 12.0.2, 12.1.3, 12.2.0, 12.3.0,
12.3.3, 12.4.0, 12.5.0, 12.7.0 and 12.7.4. Over HTTP/1.1 with a client that reads, two
groups are visible and follow the installed release: S1 `sseMessageCopy` (12.1.3:
`Expires` against `Expire`, JSON of `data` in Nest's `map()`, an id put on a copy, the
headers of a producer that completes without an event) and S2 `sseErrorEvent` (12.2.0:
the `error` event's data and the log line); 12.5.0's status text for an HttpException
that wraps an `Error` is in `sse.rs` but out of reach (`new UnauthorizedException(new
Error())` is not translated). The rest (HTTP/2, backpressure with `maxPendingDataLength`,
the paused-socket probe, a pipelined response's producer waiting for its socket, the
`finish` watcher) needs a client that stops reading or pipelines, and is a known
difference ([diagnostics.md](diagnostics.md#known-differences)).

Rejected: **a general RxJS port** (Subjects, `new Observable()` with teardown functions,
higher-order operators, schedulers): what the real apps' `@Sse` sites use is that, but
none of the ten apps reaches its `@Sse` handler today, and the sample needs none of it;
**writing the HTTP/1.1 response by hand** for event streams so that chunk sizes come out in
lower-case hexadecimal like Node's: hyper writes them in upper case, which every HTTP/1.1
client reads alike, and a second HTTP writer would be a large separate piece;
**`sse.rs` without a microtask for the uncork** (a chunk per write, as Node before #64987
sends it) or a framing chosen per Node release: the transcripts under Node 26.15 showed merged chunks,
the binary runs without Node and so cannot follow the one a user compares with, and a
client that parses events cannot tell where a chunk ends.

### WebSocket gateways (M24)

Gateways run on `IoAdapter`, Nest's default, or on `WsAdapter`. Three layers, each of which knows only the one below:

- `ws/` is the transport: a port of what `ws` and the adapter do with a connection
  (handshake, frames, limits, closing). It knows nothing of Nest and calls a
  `ws::Gateway` with the realm held. `socketio/` is the same for Socket.IO, on top of
  `ws/` ([below](#socketio-in-the-runtime-m24)).
- `gateway.rs` is `@nestjs/websockets` and the message half of the adapter: registration,
  the guards, pipes, interceptors, filters, and what a handler returns. `gateway/io.rs`,
  behind the feature `socketio`, is the half that `IoAdapter` has of its own.
- `frontend/lib/gateways.mjs` reads the decorators and knows the objects of `ws`,
  `socketio.mjs` the options and objects of socket.io. The class
  reader treats a gateway as the provider it is; the compiler asks this module about calls
  and properties. The LIR has `Program.gateways` beside `routes`, and parameters and
  enhancers use the routes' code in both backends.

*Two adapters, one pipeline.* In Nest the adapters share everything between a message that
arrived and a value to be sent, so `gateway.rs` has it once, from `run()` to `deliver()`.
Each adapter has its edge: how a message finds its handler (with `ws` one handler takes
it; with Socket.IO every handler of the event is a listener of the socket), how many are
handled at a time, and what a returned value becomes (a message; an event or an
acknowledgement). Rejected: a copy of the pipeline per adapter, because each change of
Nest's promise chain would have to be made twice; a trait over both, because only these
edges differ and a value (`Releases.socket_io`) says which applies. The frontend decides
from the program which adapter runs, before it reads a gateway: the same `client: any` is a
`WebSocket` or a `Socket`.

*Hooks on Socket.IO.* Gateways of one namespace share its `connection` stream. All their
`handleConnection()` run when the first hears of a client, then their messages are bound,
and a `disconnect` in between is held back until then. `SocketModule.close()` runs behind
an `await`, so what `process.nextTick()` defers comes after all sessions are closed; the
HTTP server stops listening in that turn, or a polling client would be told that its
session is unknown instead of finding nobody.

*The gate recognises the upgrade.* `wire.rs`, which reads request heads in front of
hyper, takes an upgrade request out before hyper sees it. Leaving that to the hyper service was tried:
hyper gives the socket back, but a frame that came in the packet of the head was already
taken for the next request. Node also upgrades request lines that hyper refuses. The check
runs only where gateways listen, so an application without one pays nothing else.

*The order of replies is not written down.* A client may send several messages in one
packet. All handlers start before any promise goes on, so the number of microtasks a
message takes decides which reply leaves first. `gateway.rs` therefore repeats Nest's
promise chain: each `async` function is one `js::async_fn`, each `await` one
`js::await_value`. A table of measured turns was rejected, because every `await` in a
guard, a pipe or the handler shifts them.

*Listeners of the application on a client.* Nest's own handlers are listeners of the same
`EventEmitter`, added right behind `handleConnection()`. `ws/events.rs` keeps the
application's in two groups, in front of Nest's and behind them, and an event is heard by
the listeners it found. Rejected: Nest's handling as an entry in one list, because a
message then passes a lock and a copy of the list for every client, where nobody listens;
one flag says so instead. A listener that is named (`client.off('message', f)`) needs an
identity, which translated closures do not have: the frontend makes one empty object where
the `const` is, and passes it along.

*Fields of another provider.* `this.service.server = server` calls a method that the
frontend adds to every provider with a field of that name. Rejected: access to fields from
outside in the LIR, because a token may stand for another class, which the backends
already solve for methods.

*Releases.* That chain changed in 12.6.0, 12.7.0 and 12.7.2. `gatewayReleasesOf()` in
`versions.mjs` turns the installed `@nestjs/core`, `websockets`, `platform-ws` and `ws`
into named booleans, and `gateway::Releases` and `ws::Releases` switch on them. The
runtime never reads a version. Below 12.5.0 (`FIXED_IN.gateways`) a gateway is refused.

*Turns.* One read of a socket is one turn: every complete frame is decoded and dispatched
under one hold of the realm, then the microtasks run. A paused client reads on in
`js::next_tick`, Node's `process.nextTick()`: once the code that runs is done, in front of
the microtasks it queued.

Rejected: **a WebSocket crate** for the framing: clients see `ws`'s own choices (which
frames get which close code, when a ping is answered, what a limit counts), and a crate
makes its own; **the adapter's options read at build time**: ports and paths come from the
environment in real applications, so they are functions that run at startup.

## The language subset (M10)

M10 widened what a method body, a parameter, a class and a module may hold, from what the 7
real apps that reach their modules write most. Each form keeps JavaScript's and Nest's
semantics in both backends and has a difftest app of its own
([difftest.md](difftest.md#current-result)); what it cannot reproduce exactly stays a
located diagnostic ([diagnostics.md](diagnostics.md#nu0004-unsupported-method-body)).
Released in 0.4.0.

### Syntax as desugaring

Destructuring, parameter defaults and optional chaining are rewritten by the frontend into
reads of hidden locals (`#t`), so LIR needs no pattern instruction: a default is
`#t === undefined ? d : #t`, evaluated where JavaScript evaluates it; `a?.b` stores the
receiver once and tests it with `IsNullish`. Loops and `switch` are structured LIR
(`Loop { body, next }`, `Block`, `Break`/`Continue { depth }`), which the VM runs with a
stack of resume points inside the same async interpreter (so `await` in a loop needs
nothing extra) and the native backend prints as labelled Rust loops. Rejected: a
general-purpose control-flow graph with jumps, which the native backend would have to turn
back into structured Rust, and lowering `for...of` to an index loop over a snapshot (an
array that grows while it is iterated must be read live, as V8's array iterator does; the
difftest has the case).

### Module scope

Module-level `const`s, `enum`s and static fields are `Program.scope` values: evaluated once
at startup, before any other application code, in the order Node runs the files' top-level
code (the load order the frontend already computes for decorators: import order, then
source position), so identity and mutation across requests hold. Literals are inlined
instead. Top-level functions are functions without `this` (`Op::CallFunction`). The same
load order decides what a decorator argument, a module's `useValue` or a scope value may
read: a binding declared later in its file, or one in a file that is still loading (a
circular import), is a diagnostic, also through a function it calls.

The rest of a file's top-level code (other than the entry file's, which runs as code) is
not run, so it is refused, located (`checkModuleStatements`, since
0.15.0): every statement other than declarations, imports and exports, and expressions
without an effect (a top-level `using` too: Node disposes of its value when the file has
loaded); an unread `const`/`let`/`var` whose initializer has an effect; `await` in a
module-level initializer; and, of every class a loaded file defines (the entry file's too,
since Node runs these when the class is defined, and class expressions inside a class's
static parts), a `static { }` block with an effect, an unread static field whose
initializer has one (a static field translated code reads is a scope value like a `const`),
and the decorators, `extends` expressions, computed member names and `enum` members whose
evaluation has one
([diagnostics.md](diagnostics.md#top-level-code-of-files-other-than-the-entry-file)). "Not
read" is known only once every method compiled: while other diagnostics exist, an unread
value that the application's code names is held back (the method reading it may be the
refused one) rather than reported with a claim that may be false.

**"Has an effect" is default-deny** (since `31fb6a2`, `LoadTime` in `handler.mjs`). Such code
passes only when every node of it is in an explicit pure grammar: literals, templates, reads
of bindings and properties, operators other than assignment, object and array literals of
pure parts, functions and classes that are only defined, and calls and `new`s whose callee,
resolved through the TypeScript checker's symbols (imports and re-exports, `const` aliases,
destructuring, object literals, element access, conditionals, the arguments a followed
function was given, the elements of the array a callback iterates), is a built-in
`builtins.mjs` lists as pure at load time (`LOAD_TIME_PURE`; the mutating ones,
`LOAD_TIME_MUTATES`, only on a value the computation just made), a package's function, or,
where a class or `enum` is defined, a function or class of the application whose own code is
pure by the same grammar (followed to a depth of four, its parameters bound to the
arguments; a constructor with `this` as a value it just made). Decorators are applied: the
value a decorator expression gives is called, through `applyDecorators()` too, and a
package's decorator has its arguments checked. Anything else is meant to be an effect, named when there
is a reason (`` assigns `shared.a` ``, `` calls `console.log()` ``) and otherwise
`` evaluates `x` (the binary cannot tell that this has no effect) ``. Why: the first two
versions were deny-lists of effect shapes (three assignment operators, callees recognised by
their syntax, decorators by the declaration their name resolves to), and both verifications
of the 0.15.0 candidate walked new shapes through them: `*=`, `||=` and `??=`, a destructured
`Object.assign`, a callback parameter holding `console.log`, a decorator reached through a
`const` alias, an object's property or `applyDecorators()`. A deny-list fails open on every
form nobody listed; an allow-list fails closed on the forms it does not list, so an unlisted
form becomes a refusal with a true message, visible and cheap to widen with a probe, instead of
a silent difference. It is best-effort all the same: the grammar is the walker's reading of
the code, and a wrong entry in it (a form taken as pure that is not, a value taken as made by
the computation that is not) lets the code pass; the candidate's third verification found seven
such forms at `b8cee81` (`Object(x)` as a new value, a write through a local object's member,
a reassigned `let`, a callback typed `any`, a built-in calling back later, `readFileSync()`
with a writing flag, a dotted `namespace`), closed at `51807df` with an audit of every entry
of `builtins.mjs` (function parameters, options that write, arguments it changes or iterates;
the iterating and converting ones stay [known differences](diagnostics.md#known-differences),
with the check's other limits). The
cost was measured before committing it: the frontend's output for the 77 difftest app
directories and the 39 samples stayed byte-identical, and the real-app corpus got 34 more refusals in 3 apps (11,444 → 11,478), each a true effect of a decorator or a
package decorator's argument.
The fourth verification, at `d16353f`, found that the check
asked a decorator only for its effects, not for what it returns (TypeScript's `__decorate`
puts a decorator's result in place of the class or uses it as the member's descriptor), and
read an unread value's initializer but not its pattern's defaults; both are refused since
`61d7f90`, and four more forms the grammar takes as pure (a `reduce()` accumulator replaced
by the callback's result, `unshift()` on a local literal, a base constructor returning
another object, a followed call cached by call site) are listed as known differences.
The fifth, at `b16db56`, found `applyDecorators` recognised only by its import (a `const`,
destructuring or conditional holding it hid the decorators it applies) and decorators
returning `null` refused although reflect-metadata's `Reflect.decorate` ignores `null` as it
does `undefined`. Both are fixed at `af8ffbf` with the walker's own value resolution: the
callee is asked for the values it resolves to, as for any other call, instead of for its
import symbol, and an application's function a decorator returns a call of is followed for
what it returns; a value typed `void` that is not followed stays refused, since TypeScript
lets a function typed to return `void` return anything.
Two choices keep common code passing, both [known differences](diagnostics.md#known-differences):
a `throw` is pure (Node then fails the file's load and exits, the binary starts; refusing it
refused 339 sites of five corpus apps in a trial run, 330 of them argument checks such as
`if (!roles.length) throw new Error(..)` in the decorators of bookorbit and multiwa), and a package's code is not followed (a package's call, `new` and
decorator, a workspace library's `.d.ts` build, a function typed by a package: thousands of
pure sites, and following them means running the package). Where a class or `enum` is
defined, the application's functions are followed into instead of counted as effects: a
decorator is an application function by definition, and counting each call would refuse
every `(...roles) => SetMetadata('roles', roles)` helper; the unread-value rule keeps
counting them, its documented and measured rule. Rejected: following calls there too, which
would make an unread `const made = make()` pass or fail with `make`'s body, far from the line
reported. Deferred, not rejected: running every top-level statement exactly, which means
slotting each file's top-level code into the scope's order (the order exists already: the
load order plus source position) and carrying it through IR, LIR, the VM and the native
backend, about two to three days; a package call inside that code would still be package
code. Until that milestone the refusal keeps the code that runs at load time from being
silently different, but for the [known differences](diagnostics.md#known-differences) it does
not see (a package's code, and the application's code that the language calls implicitly:
getters and setters, conversions, iterators, thenables). Rejected: keeping these statements a
known difference (as M10 did): users cannot see it, and a top-level `process.env.X = ...` in
another file quietly broke the argument below that application code cannot write
`process.env`.

### Classes and inheritance

A class that extends another class of the application is read by the frontend as one class:
one constructor body that runs each base's parameter properties, field initializers and
constructor body at its `super(...)`, methods and getters of the whole chain with overrides
winning (also when a base method calls them), and `super.m()` as a hidden method
`#super:Base.m`. The runtime and LIR stay unchanged by inheritance; `instanceof X` is true
for `X` and every class of the application that extends it. Constructor bodies run in the
container's instantiation order, which makes that order observable; `difftest/apps/module-scope`
checks one module's against Nest's. The alternative, prototype chains in the runtime, would
make every property read walk a chain, for what the build can resolve once.

### Exceptions

`Op::Try { body, catch, finally }` runs each block on its own: the VM in a separate
interpreter run on the same frame (a `break` or `continue` leaving the blocks travels out as
a jump), the native backend as a closure, or `async {}` awaited, returning a `Completion`
(normal, return, jump) that a `match` then carries out, so that `finally` can run after any
of them and replace it with its own, as JavaScript does. A caught value is opaque: it can be
thrown again, tested with `instanceof`, and read only where TypeScript's narrowed type
proves it is an `HttpException`, whose message and name come from its constructor
arguments. Everything else about a caught error (`message`, `stack`, printing it) is V8's
or a package's text, which nest-ultrafast cannot reproduce, so it is a diagnostic.
Rejected: proving that a `try` block cannot raise a V8 error, which nearly every property
read can. An error the runtime raises because it cannot do what Node would is never caught
and skips `finally`: it must reach the 500 and its log line.

**Caught errors since M11: exact or refused** (IR 21 / LIR 15, since 0.5.0). The text of a
caught error is read where the binary knows it is Node's, and refused at run time where it
is not, instead of being proven at build time. A runtime error carries its text and
whether that text is exact (`Thrown::Error(JsError { text, exact, shown })`): exact are
errors the application makes (`new Error(message)` and the six standard classes),
`HttpException`s, and the errors of packages whose texts are ported and compared with Node
(jsonwebtoken's, V8's `SyntaxError` of the `JSON.parse` it does, passport's `No auth
token` and unknown strategy, `ConfigService.getOrThrow()`); not exact are the `TypeError`s
and `RangeError`s the runtime raises with V8's wording, whose kind is right but whose text
may not be. The frontend accepts `e.message`, `e.name`, `String(e)`, `` `${e}` ``,
`e.toString()`, `e?.message` and the binding as a `Logger` or `console` argument on any
`catch` binding (IR `CaughtRead`); the runtime answers an exact text, and for an inexact
one the request answers a 500 with a log line saying the text is V8's. Printing follows
`util.inspect` (`Thrown::printed`, `js/inspect.rs` `format_error`): the stack's first
lines, then the error's own enumerable properties (an `HttpException`'s `response`,
`status`, `options`, `cause`; jsonwebtoken's `expiredAt` and `date`), without V8's frames,
which a binary does not have ([known differences](diagnostics.md#known-differences)). A
string a package rejects with (eventemitter2's `emitAsync('error')`) stays a string
(`Thrown::String`): `instanceof Error` is false and `String(e)` is the string. Rejected:
a static proof that only the application's errors reach a `catch` (undecidable in
practice: almost every `try` body can raise a V8 error), and accepting only
`new Error(literal)` sites (it would need to track which throw reaches which catch, and
would still be wrong for a V8 `TypeError` in the same body).

### Reads of prototype names (M11)

`payload.sub` reads a property that `String.prototype` also has (`sub()`, a legacy HTML
method), so on a value whose type is `any` the frontend cannot know whether V8 returns
the payload's claim or a function. Names of `Object.prototype` (`toString`, `constructor`)
stay `NU0004`; a name that only `String`, `Array`, `Number`, `Boolean` or `Promise`
prototypes have is read with a checked get (IR `checkedMember`, IR 19; LIR `GetChecked`,
LIR 13; `js::get_checked`): on a plain object or a null-prototype object it is the own
property or `undefined`, as in V8, and on a value whose prototype has the name (a string,
an array, a class instance without that own property) the request is refused with a 500
and a log line ([known differences](diagnostics.md#known-differences)).

### Standard library calls (M12)

Before M12 every built-in call the subset knew (`parseInt`, `Promise.all`, `push`, `find`,
...) had its own IR node, LIR op, VM arm and code generator arm: six edits in four crates
per call, and two backends to keep equal each time. The real apps call a few hundred
different built-ins (strings, arrays, `Date`, `Map`/`Set`, `JSON`, Node's modules), so M12
adds one path that every standard library call takes and keeps the semantics in one place,
the runtime that both backends link.

1. **The registry** (`frontend/lib/builtins.mjs`). A call is matched by the declaration
   TypeScript resolves for its callee, never by its text: a method declared on
   `interface String` in a `lib.*.d.ts` file is `String.prototype.trim`, a member of
   `DateConstructor` is `Date.parse`, a call signature is `Boolean`, a construct signature
   `new Date`, a member of the `Math` or `JSON` object `Math.max`, a global function its
   name, and a function of `@types/node`'s `crypto` module `crypto.createHash`. An alias or
   an import under another name resolves to the same declaration, and an application's
   own `trim()` never matches. The registry holds `SUPPORTED` (the ids the runtime runs),
   `REFUSED` (an id with its precise reason: `localeCompare` and `toLocale*` need ICU's
   locale data, `match`/`search` a regular expression engine, `Math.pow` V8's fdlibm port),
   `CONSTANTS` (`Math.PI`, `Number.MAX_SAFE_INTEGER`, folded to number literals),
   `CALLBACKS` (which argument is a callback and how many parameters it may take) and the
   receiver types each method accepts. `handler.mjs` consults it right before the generic
   "this call is not supported yet", and `newExpression()` for every class that is not the
   application's; an id that resolves but is not supported gets its own message
   (`` `Array.prototype.keys()` is not supported yet ``).
2. **One IR node and one LIR op.** IR 22 `{ kind: 'builtin', id, this?, args, callee,
   prototypes, callbacks? }`; LIR 16 `Op::Builtin { builtin, this, argc, callee,
   prototypes, closures }`. `verify()` checks that the id is in `lir::BUILTINS` and that a
   `.prototype.` id has a receiver.
3. **One runtime entry.** `js::builtins::call_with(id, this, args, callee, prototypes,
   callbacks)` dispatches to the `js/` modules (string methods and the case table, number
   formatting, `Math`, `date.rs`, `collections.rs`, `arrays.rs`, `objects.rs`, `node.rs`).
   The VM has one `Op::Builtin` arm (a callback wraps `call_closure`), the native code
   generator one arm that emits the call with a closure matching on the callback index.
   Adding a built-in is a row in `SUPPORTED`, `lir::BUILTINS` and the runtime's `IDS` and a
   match arm; the engine test `builtin_lists_agree` keeps the three lists equal and runs
   every id.
4. **The value decides at run time.** A prototype method dispatches on the value, as V8
   does: a field typed `string` can hold a number from a JSON body, and a receiver typed
   `any` gets the method of what it holds. A value whose V8 prototype has the method but
   whose kind nest-ultrafast does not run it for (an array's `keys`) answers a logged 500;
   a value without it gets V8's `x.trim is not a function`. Methods whose names other
   objects have too (`get`, `set`, `has`, `next`; `Buffer`'s and `URL`'s) need a receiver
   typed as that class.
5. **Objects with internal slots.** `Date`, `Map`, `Set`, their iterators and Node's
   objects (`Buffer`, `URL`, `URLSearchParams`, `Hash`) are an `Object` with a `ClassRef`
   variant (`Date(f64)`, `Collection`, `Iterator`, `Node`), as the specification gives them
   internal slots: identity, `typeof` `'object'` and no own properties come for free, and
   only the places that read the slot (ToPrimitive, JSON, `util.inspect`, the serializer,
   `instanceof`, iteration) changed. A `Map`'s table is the specification's list with
   holes, so an iterator is a position and iteration stays live as in V8.

Exactness is shown by generated inputs compared with Node in
`runtime/tests/{builtins,dates,collections,arrays,node}.rs` and by the five `stdlib-*`
difftest apps. Where V8 or Node changed between versions, Node 26 is the reference: `sort`
follows V8 14.6, which sorts fewer than 8 elements in place by binary insertion (Node 22
and 24 run TimSort's runs there and call the comparator with other pairs), and the case
mappings are Unicode 18.0's; the tests and cases CI runs on Node 22 avoid those inputs.

Rejected:

- **One IR node and LIR op per built-in**, the pattern before M12: six edits in four crates
  for every call, and the two backends to keep equal each time.
- **An embedded JavaScript engine for the standard library.** The
  [interop spike](design/js-interop-spike.md) measured QuickJS at 4 to 19 times slower than
  Node per call (V8 would add 44 MB), and its results would be QuickJS's, not V8's.
- **Rust's standard library and crates used directly for the semantics.** Each differs
  from V8 somewhere: `f64::round(-0.5)` is `-1` where `Math.round` gives `-0`,
  `format!("{:.1}", 1.25)` rounds half to even where `toFixed` rounds the tie up,
  `char::to_uppercase` has no final sigma rule, and `slice::sort_by` calls the comparator
  with other pairs than V8's TimSort. The runtime ports V8's and Node's own code
  (`array-sort.tq`, `DoubleToRadixCString`, `ParseES5DateTime`, nbytes' decoders) and
  checks it against Node.
- **Matching calls by name** (`x.trim()` on anything): an application's or a package's
  method of the same name would run the built-in.

### The request and the response

`@Req()` is the object guards get from `getRequest()`, plus Express's `path` getter and
`get(name)` with a literal name. `@Res()` is a reference to the request's response state
(`runtime/src/response.rs`): its methods are reproductions of Express 5's (`send` with its
`ETag` and freshness, `json`, `redirect` with `res.format()`'s negotiation, `cookie` as
`cookie` 0.7 serializes, `sendStatus` with the application's `statuses`), and the values
Express takes from `mime-types` and `statuses` are computed by the frontend from the
application's own installed packages. A route with `@Res()` replies through
`response::finish`; every other route keeps the reply path it had. The response object
may only be the receiver of a method call in a statement: as a value it could be stored
or passed on, and the build could no longer see what is sent. A handler that owns the
response and never sends is answered with a 500 where Node would leave the request open
([known differences](diagnostics.md#known-differences)).

## Packages

Most corpus apps that do not build are blocked by a package rather than by Nest's core
(31 of 34 before M5, see [corpus/README.md](../corpus/README.md)): `ServeStaticModule`,
`CacheModule`, `EventEmitterModule`, `TypeOrmModule`, ... A package's behavior has to be
reproduced like Express's and Nest's, and checked the same way. M5 adds the layer those
packages go into, and three packages: `@nestjs/serve-static`, `@nestjs/cache-manager` and
`@nestjs/event-emitter`. M9 adds `@nestjs/observe`, which the default `nest new` app
wires ([below](#nestjsobserve)), and `@nestjs/config`, the package real applications
use most ([below](#nestjsconfig)). M10 adds the decorators of `@nestjs/swagger`, which
only record metadata and so have no half in the translator or the runtime
([below](#nestjsswagger)). 0.5.0 (M11) adds `@nestjs/jwt` ([below](#nestjsjwt)) and
`@nestjs/passport` with passport-jwt and passport-local ([below](#nestjspassport)), whose
strategies and guards are classes of the application that extend a package's mixin.

### One module per package, in each half

A supported package is identified by its **import specifier** (`@nestjs/serve-static`),
and has one module in each of the three places that know something about it:

| Half | File | What it knows |
| --- | --- | --- |
| frontend | `frontend/lib/packages/<name>.mjs` (`serve-static.mjs`, `cache-manager.mjs`, `event-emitter.mjs`) | which exports it handles (`ServeStaticModule.forRoot`, `CacheInterceptor`, `@OnEvent`), which versions are supported, how the call's options are read and checked; it records them as facts in the IR |
| translate | `crates/nest-ultrafast-translate/src/packages/<name>.rs` | what the package means to the program: checks that need the whole program (the global prefix, path syntax), what its modules provide and export, what it mounts, creates and subscribes as data of the lowered program, and the Rust the native backend prints from that data |
| runtime | `crates/nest-ultrafast-runtime/src/packages/<name>/` | what the package does while the app runs |

Each half has a **registry**: `PACKAGES` in `frontend/lib/packages/index.mjs` and in
`crates/nest-ultrafast-translate/src/packages/mod.rs` (a `Package` trait object per
package). The core asks the registry and never names a package:

- `collect.mjs` meets `X.method(...)` in `imports` where `X` is declared in
  `node_modules/<specifier>/`. If a registered package declares it, the registry checks
  the installed versions and calls the package's reader for that method, which returns
  the options as JSON (or reports diagnostics); the IR module gets a `package` record
  (`specifier`, `version`, `export`, `method`, `options`). Any other package keeps the
  old `NU0005` ("dynamic modules of packages are not supported yet").
- The translator's `packages::check` runs the package's own checks before the wiring,
  and the lowering asks `Package::layers` for each package module, in the order of the
  modules' `onModuleInit` hooks (`Plan::init_modules`), and lists what it returns in
  `bootstrap.layers`; codegen prints each with `Package::rust_layers` and adds it to the
  `App` (`.layers(...)`).
- The runtime core provides extension points, not packages: `middleware::Layer` (an
  Express `app.use()`/`app.get()` entry) and `App::layers`. The dispatcher runs the
  layers after the routes and before Nest's not-found handler, with Express's rules for
  errors (an error skips ordinary middleware and reaches error middleware), then Nest's
  error handler.

A package module is a module of the container like the application's own: it takes part
in the scan, the container order and the hook order. Its IR lists are empty; what it
provides and exports comes from the translator's package module (`Package::module`).

### What a package can contribute

serve-static only mounts middleware. cache-manager and event-emitter need four more
kinds of export, and each is one field of the frontend package module, one method of
the translator's `Package` trait and runtime code, with the core still asking the
registry:

| Kind | Example | Frontend (`index.mjs`) | Translate (`Package`) | Runtime |
| --- | --- | --- | --- | --- |
| module | `CacheModule.register()`, `EventEmitterModule.forRoot()` | `modules`: reads the call's options | `module`: providers, exports, globality, and the classes that make them (factory data each, printed by `rust_factory` as a `di::Factory`) | the factory's value (`Cache`, `EventEmitter`) and its methods by name (`Factory::dispatch`) |
| injectable | `EventEmitter2` as a parameter type, `@Inject(CACHE_MANAGER)`, `Cache` | `injectables`: the token (IR `Token::Package`) and the methods translated code may call on it | `classes`: the token's class; the module's providers resolve it | `di::call` reaches the methods through the factory's dispatch |
| enhancer class | `@UseInterceptors(CacheInterceptor)`, `APP_INTERCEPTOR` with `useClass` | `enhancers`: by class only (IR `Enhancer::Package`); `new CacheInterceptor()` is NU0010 | `classes` (its constructor parameters, resolved with Nest's rules) and `rust_enhancer` (the interceptor made from the container's instance) | `pipeline::Interceptor` |
| decorator | `@CacheTTL()`, `@CacheKey()`, `@OnEvent()` | `decorators`: `metadata` ones are `SetMetadata` (read by the `Reflector`), `method` ones are recorded on the method (IR `Method.decorators`) | `data`: what the whole program contributes (every `@OnEvent()` listener), printed by `rust_items` as Rust statics | a lifecycle hook of the package's class uses them with `di::discovered()` |
| configuration factory (M9) | `load: [databaseConfig]`, `ConfigModule.forFeature(catsConfig)` | a module reader's `context.provide(provider)`: an IR `useFactory` provider of the call's module, its function compiled by `compileFactory` like the application's own | `module`: classes whose dependencies are those providers' tokens | the core calls the factory; the package's class gets its value |
| static module (M9) | `imports: [ConfigModule]` | `staticModules`: one IR `package` record with the method `''`, however often it is imported | `module` of that record | |
| top-level call (M9) | `export default registerAs('database', () => ({ ... }))` | `topLevel`: allowed at the top level of a file; the reader that uses the result checks the call | | |
| metadata-only decorator (M10) | `@ApiTags()`, `@ApiProperty()`, `@ApiOkResponse()` | `inert`: where each may be (`on`) and a reader of its arguments; checked in every loaded file by `checkInertDecorators`, then left out by the class readers wherever they accept them | | |
| base class (M11) | `class JwtStrategy extends PassportStrategy(Strategy)`, `class JwtAuthGuard extends AuthGuard('jwt')` | `bases`: `readPackageBase()` ends the class chain at the package's call, and its reader returns what the class gets from it as IR (its `super(...)` call, the methods it inherits, what `super.method()` calls) | | `packages::call(name, args)`, reached by IR `Expr::Package` and LIR `Op::Package` in both backends |
| start (M9) | `ConfigModule.forRoot()` reading `.env` | | `rust_start` (engine: `start`): what runs before the application's code, from the package's `data` | a function the generated `main()` (or the engine) calls first |
| factory (M9) | `export const { ObserveModule, ObserveInstrument } = createObserveModule()` | `factories`: a function called once at the top level of a file and destructured; its result's properties are modules (`ObserveModule.forRoot()` is read by `modules.ObserveModule`) or the `instrument` of `NestFactory.create()` (IR `bootstrap.instrument`) | `data` reads `bootstrap.instrument` | a hook of the module's class installs a `log::RequestHook` |

`di::discovered()` is Nest's `DiscoveryService`: the class instances of every module's
providers (container order, `providers` order, aliases left out), then of every
module's controllers. A controller method whose only decorators are a package's method
decorators is not a route.

### @nestjs/cache-manager

`CacheModule.register(options)` without `stores` is cache-manager 7's `createCache()`
over one Keyv 5 instance with a `Map` and no serializer: an entry holds the value itself
(an object is cached by reference). `set(key, value, ttl)` uses `ttl ?? options.ttl` in
**milliseconds**; Keyv turns `0` into no expiry and a number into `expires =
Date.now() + ttl`, and `get` deletes and misses an entry once `Date.now() > expires`
(so a negative TTL has expired at once). Each `register()` call is a cache of its own;
`isGlobal` makes it visible everywhere, and a module's own import wins over the global
one. `Cache` is an alias of `CACHE_MANAGER` (`useExisting`).

`CacheInterceptor` is created by the container in the module of the controller (or of
the `APP_INTERCEPTOR` provider), with that module's `CACHE_MANAGER`. Its key is
`@CacheKey()` of the handler if there is one, whatever the method, else
`request.originalUrl` of a `GET` request (path and query as sent, global prefix
included), else nothing and the request is not cached (`HEAD`, `POST`, ...). The TTL is
`@CacheTTL()` of the handler, else of the class, else the module's. It sets
`X-Cache: HIT` or `MISS` before the handler runs (so a miss's exception keeps it),
answers a hit with `of(value)` without running the handler or the pipes, and on a miss
stores what the handler emits in a `tap` nobody awaits; a cached `null` or `undefined`
is a miss. Express's freshness check still runs on a hit (`If-None-Match` gives a 304).

The sample delays its handler with `await new Promise(resolve => setTimeout(resolve,
3000))`, which the core supports since IR v9 (see [Timers](#timers)), so concurrent
requests for a new key all miss, as in Node.

### @nestjs/event-emitter

`EventEmitterModule.forRoot()` is global by default and provides one `EventEmitter2`
(eventemitter2 6 without wildcards): listeners by event name, in the order they were
added, `prependListener` putting one first. `emit(event, ...args)` calls the listeners
of the event synchronously, on a copy of the list, and returns whether there was one;
`emit('error')` without a listener throws (a 500 from a handler). `emitAsync` calls them
the same way and returns `Promise.all` of their results. Names are plain property keys:
`order.*` is an event name like any other.

The package's `EventSubscribersLoader` subscribes the listeners in its
`onApplicationBootstrap`, so an event emitted in an `onModuleInit` (or an application
provider's `onApplicationBootstrap` that runs before it) reaches nobody. It walks the
`DiscoveryService` order, each instance's methods in declaration order and each
method's `@OnEvent()`s bottom to top, then registers the prepended subscriptions by
ascending priority (each one prepended, so the highest runs first) and then the others
by descending priority, ties in discovery order. Each listener is Nest's wrapper, an
async function `try { return await instance[method](...args) } catch (e) {
logger.error(...) }`: a listener that throws stops neither the others nor the emitting
code, its error goes to stderr, and in `emitAsync`'s results it is `undefined`. An async
listener runs up to its first `await` during `emit()`; the rest runs in the microtasks
after the handler. The listeners are removed in `onApplicationShutdown`.

What would change when or whether listeners run is not reproduced and is NU0010:
wildcards and the other emitter options, `async`/`nextTick`/`promisify` listeners,
`suppressErrors: false`, array or symbol events. eventemitter2's max-listeners warning
(more than 10 listeners for one event) is a Node process warning on stderr and is not
printed.

### @nestjs/observe

The default app of `nest new` (`@nestjs/cli` 12.0.15) wires `@nestjs/observe`, Nest's
APM agent: `export const { ObserveModule, ObserveInstrument } = createObserveModule();`
at the top of `app.module.ts`, `ObserveModule.forRoot({ appKey:
process.env.OBSERVE_APP_KEY ?? 'YOUR_APP_KEY', appSecret: process.env.OBSERVE_APP_SECRET
?? 'YOUR_APP_SECRET', serviceId: '<project>' })` in its `imports`, and
`NestFactory.create(AppModule, { instrument: ObserveInstrument })` in `main.ts`. Until
someone links a project, the keys are those placeholders and the agent sends nothing.

**What is reproduced: Observe unconnected, as measured.** With real Nest 12.6.3 and
Observe 0.3.30 and no configuration, the app opens no socket and no worker thread,
mounts no route and adds no header: every response is byte for byte the one of the same
app without Observe (the baseline compared them, and `difftest/apps/nest-new` keeps
doing it). What Observe adds is in the log, and the runtime
(`crates/nest-ultrafast-runtime/src/packages/observe`) writes the same lines:

- at startup, `ObserveAgentWorker`'s notice: `LOG ... Observe is installed but not
  connected yet: ...`, a `WARN` worded for deployments when `NODE_ENV` is `production`,
  or `Observe is disabled (enabled: false): ...`;
- while a request runs, every line of Nest's logger ends with `   Trace ID: <id>`, also
  with `enabled: false`. The id is the request's `x-request-id` when that is 1 to 128
  characters of `A-Z a-z 0-9 . _ : -` (Node joins a repeated header with `, `, which is
  not), else a new random UUIDv7. A timer the request's code starts keeps the request's
  id, as `AsyncLocalStorage` does;
- without the `instrument` option (and not disabled), each request a route handled,
  including one a guard or a pipe rejected, logs `ERROR [OperationTraceRegistry]
  Operation "<METHOD> <route path>" produced no spans ...`, after the
  `ExceptionsHandler` line of a 500; the first one carries a paragraph of help. A request
  no route matched logs nothing.

`difftest/observe.mjs` compares these lines with real Nest's (prefix, stream and
Node's stack aside), for the `nest new` app and for `difftest/apps/observe` (no
`instrument`, a global prefix, a guard, a pipe, a timer, 500s).

**How it is wired.** The frontend's package module reads `createObserveModule()` (no
options) and `ObserveModule.forRoot()` (`appKey` and `appSecret` the placeholders,
directly or as the fallback of `process.env.NAME ?? ...` or `||`; a string `serviceId`;
a boolean `enabled`), and `bootstrap.mjs` reads `instrument` through the registry
(IR `bootstrap.instrument`). The translator gives the module one class,
`ObserveAgentWorker`, whose factory data are the options, and the package's data is
whether the instrument was passed. The class's `onModuleInit` logs the notice and
installs a `log::RequestHook`. That hook is the one extension point this needed in the
core (`crates/nest-ultrafast-runtime/src/log.rs`): the dispatcher asks it for a
`RequestLog` when a request arrives, makes that the current log while the request's
code runs (and carries it into the request's timers), appends its suffix to the lines
of Nest's logger (`log::nest`), and calls `routed(method, path)` once a route's reply
is made. The core does not know what a trace id is.

**What is not reproduced, and fails instead.** Observe's agent sends telemetry once it
has keys: a worker thread posts batches to `https://observe-api.nestjs.com` (or
`OBSERVE_ENDPOINT`). nest-ultrafast does not send telemetry, and must not silently not
send it:

- in the source, keys that are not the placeholders, `appKey: process.env.X` with no
  placeholder fallback (what `npx @nestjs/observe link` writes), and the options that
  shape what is sent (`endpoint`, `otlp`, `openTelemetry`, `forwardLogs`,
  `runtimeMetrics`, `serviceVersion`, ...) are `NU0010` where they are written, as are
  other options (`debug`, `http`, ...), `forRootAsync()`, `createObserveModule()` with
  options, a second `createObserveModule()` or `ObserveModule.forRoot()`, injecting
  `TracerService` (custom spans and metrics), `@Objective()` and any other call of the
  package at the top level of a file;
- at startup, the agent's own resolution of the keys is done on the environment: the
  option's expression (`process.env.NAME ?? 'YOUR_APP_KEY'`), then
  `OBSERVE_APP_KEY`/`OBSERVE_APP_SECRET` in place of an empty or placeholder value. If
  either key is then anything but its placeholder, or `OBSERVE_ENDPOINT` is set, the
  binary stops before it listens: `nest-ultrafast: the environment configures
  @nestjs/observe to connect and send telemetry (appKey is taken from
  OBSERVE_APP_KEY, which is a key), which nest-ultrafast does not reproduce: ...`, exit
  status 1, the values not repeated. With `enabled: false` the environment is ignored,
  as Observe ignores it. A single key (Observe would warn that the other is missing and
  send nothing) is refused too: that path's wording was not measured.

**Why this boundary (owner decision, 2026-12-14).** Observe is source-available, not
MIT, since 0.3.21: its license allows using it to send telemetry to Observe's service
and forbids derivative works that change where telemetry goes. Reimplementing the
agent's sending or its wire format could be such a derivative. The unconnected path
needs no telemetry code, and it is what every `nest new` app runs until it is linked,
so that is what is supported, written from the measured behavior, not from the
package's code. Rejected: **porting the agent** (the license, and a large APM client
with batching, gzip, back-off and OTLP export for a feature the app does not use until
it is linked); **accepting the wiring and doing nothing** (the trace ids and the
notice are observable, and keys set in production would silently send nothing);
**rejecting the default app** (the first thing a NestJS user builds would not build).

### @nestjs/config

`@nestjs/config` 12.1.1 (the current release, for `@nestjs/common` 11 and 12) is in
most real applications. What it does is reproduced from its source and compared with
it, not translated:

- **Env files, before anything runs.** `ConfigModule.forRoot()` reads its env files
  while the module that calls it loads, before `NestFactory.create()`: `envFilePath`
  (a path or a list, relative to the working directory), else `.env` of the working
  directory, skipping files that do not exist. Each file is parsed by dotenv 18.0.3's
  `parse` (the package's default parser: the regular-expression one), which the runtime
  matches with a small backtracking matcher of that one expression, so its odd cases
  (`KEY\n=value`, an unterminated quote, `NAME: value`) come out the same;
  `tests/config.rs` compares it with dotenv on 1,861 generated files. The first file
  that defines a variable wins; a value with a NUL character ends the application.
  Each variable is assigned to `process.env` unless the process already has it (an
  empty string counts), or always with `override: true`. The binary runs this first
  thing (`Package::rust_start`, the engine's `start`), so `app.listen(process.env.PORT
  ?? 3000)` and every factory see the files' variables, as in Node.
- **`process.env` is the runtime's.** `crates/nest-ultrafast-runtime/src/env.rs` is
  the process's environment plus what was assigned since; translated code reads it
  with `process.env.NAME` (a core expression since IR 12: `@nestjs/config` factories
  are full of it, and so are services), and the listen port and Observe read it too.
  Nothing writes it but the env files.
- **The configuration.** A `load` factory, `forFeature()`'s factory and the function
  `registerAs(name, fn)` wraps are application code, translated like a `useFactory`
  (the frontend's `compileFactory`) and made providers of the call's module under
  Nest's tokens (`CONFIGURATION(name)`). The module's `ConfigService` class injects
  them and merges their values into the one configuration object of the process (the
  package's global `CONFIGURATION_TOKEN`), as its `CONFIGURATION_LOADER` does: a
  `registerAs` value under its name (`setProperty`), a plain factory's into the root
  (`Object.assign`). Every `ConfigService` is the same instance in Nest, so the
  runtime keeps the state in the process and each instance answers the same.
- **`get(path, default)`** looks the property path (es-toolkit's `toPath`: `a.b`,
  `a[0]`, a key that exists as it is) up in the configuration, then in `process.env`
  (unless `skipProcessEnv`), then gives the default (`{ infer: true }` is not one);
  a path never reaches a member of a built-in prototype (`constructor`, `toString`).
  `getOrThrow` throws Nest's `TypeError: Configuration key "x" does not exist`, a 500
  from a handler. `cache: true` changes nothing observable: it caches values of
  `process.env`, which nothing changes after startup.

`ConfigModule.forRoot()` is global with `isGlobal`; `forFeature()` and `ConfigModule`
imported by itself provide `ConfigService` to the importing module. The difftest apps
`config` (two env files, every parser case it found, `load` with a plain factory and
`registerAs()`, `forFeature()`, paths, defaults, `getOrThrow`, `process.env` directly),
`config-override` (`override`, `skipProcessEnv`, an async factory, `ConfigModule` by
itself) and `config-ignore` (`ignoreEnvFile`) run both servers in the app's directory,
with variables of the process from `difftest/cases/<app>.env.json`.

**Not reproduced, and rejected where it is written (`NU0010`):** `expandVariables`
(dotenv-expand), `validate`, `validationSchema` and `validationOptions` (the
environment is not validated), a custom `parser`, a second `forRoot()`, `set()`,
`changes$` and any other `ConfigService` member, and injecting a namespace by its
`KEY` (`@Inject(databaseConfig.KEY)`: inject `ConfigService` and `get('database')`
instead). Rejected alternatives: **porting dotenv's parser as hand-written rules**
(its expression decides results through backtracking, `\s*` crossing lines and quotes
searched across the file; rules written from reading it missed cases a matcher of the
expression does not); **reading the env files at build time** (a binary is deployed
with another `.env`, or none, and Nest reads it where the process runs);
**evaluating configuration factories in the frontend** (they read `process.env`, which
only exists at run time); **a mini language for factories** (the core's `useFactory`
lowering already runs them in both backends).

### @nestjs/swagger

`@nestjs/swagger` (`>=12.1.2 <13.0.0` since M16; `>=12.1.3` before) is supported for its
decorators, which only record OpenAPI metadata, and since M16 for
`SwaggerModule.setup()` ([below](#swagger-setup-m16)). Each accepted decorator was read in
the package's source (`dist/decorators/*.js`): it calls `Reflect.defineMetadata()` under
a `swagger/` key on the class, the prototype or the method, and returns what it was given
(or nothing), so it never replaces a class or a method; nothing registers a route, and no
key is one that Nest, class-validator or class-transformer reads. Only
`SwaggerModule.createDocument()` reads that metadata, and that runs when the application
is built, not in the binary. So the frontend leaves these decorators out
of the IR (`inert` in `frontend/lib/packages/swagger.mjs`; there is no translator or
runtime module), and only checks what Node still does when the class is defined:

- **The arguments run.** They must only read values that exist then
  (`loadTimeProblem` in `frontend/lib/packages/values.mjs`): literals, object and array
  literals, template strings of primitives, functions (which these decorators do not
  call, except a function `enum` of `@ApiParam()`/`@ApiQuery()`/`@ApiBody()`/
  `@ApiHeader()`, which is NU0010), module-level bindings that are initialized at that
  point of the load order (`LoadOrder.valueAt`, the check decorators already get), and
  properties of values that cannot be `null` or `undefined` then (enums, classes,
  namespace imports, object literal `const`s). The calls `getSchemaPath()`, `refs()`,
  `Object.values()` and `Object.keys()` only read. Anything else (a helper call, `new`,
  a property of a value that may be missing) is NU0010: evaluating it could act or throw,
  and the binary would not.
- **The decorator runs.** It throws or logs for a few shapes, which are NU0010: a method
  decorator on a class (`descriptor.value` of `undefined`), `@ApiExtension()` without an
  `x-` key, an object in `@ApiTags()` (a warning for `parent`/`kind`), and an
  `@ApiResponse()` whose options are not an object literal (it writes `type`, `isArray`
  and `description` into them, which code reading a shared object would see).

Not accepted: `@ApiLink()` and `@ApiDefaultGetter()` (they read `.prototype` of an
argument and write metadata on another class), the mapped types (`PartialType`,
`PickType`, `OmitType`, `IntersectionType` make classes at run time and copy
class-validator and class-transformer metadata: a DTO extending one is NU0003 like any
DTO inheritance), a `Reflector` read of a `swagger/` key (NU0004: the metadata is not
recorded), and, until M16, the CLI plugin (since M16 it is accepted under the tsc
builder, where the build emits the application with it, [below](#swagger-setup-m16)).
`nest build` with the tsc or webpack builder runs the
plugin's transformers (`dist/plugin/visitors`), which add a static
`_OPENAPI_METADATA_FACTORY()` to each DTO class, returning every field's initializer as
`default` and its enum as an eager reference (`require("./role.enum").Role`), and an
`@ApiResponse()` with a `require()`d `type` to each route handler. `@ApiProperty()` calls
that factory while the class is defined, so field initializers run and files load at
other points than the source says. Until M16 the frontend reported the plugin entry of
`nest-cli.json` (NU0010); since M16 it reads the program with the files' load order the
plugin's emit gives (`loadorder.mjs`) under the tsc builder, and reports the plugin only
where that emit is not reproduced (webpack, tsconfig `paths`, the `@nestjs/swagger/plugin`
spelling). The swc builder runs the plugin read-only (it writes
`metadata.ts` for `SwaggerModule.loadPluginMetadata()`), which changes nothing that runs.

Proof: `difftest/apps/swagger` (controllers, handlers, a DTO under two
`ValidationPipe`s and a class created with `new`, all decorated). It also showed what a
documented-only field does to `ValidationPipe`: `plainToInstance()` creates the DTO with
`new`, so with `useDefineForClassFields` every field exists (as `undefined`) before the
body's properties are copied; the runtime now does the same (IR `Dto.defineFields`, LIR
`Dto::define_fields`), which fixes the key order and lets a second pipe with
`forbidNonWhitelisted` reject the fields the first one defined.

Since M11 the argument check follows literal values further (`valueOf()` in
`values.mjs`): shorthand properties, spreads of object literals, array elements at a
literal index, regular expressions' `source` and `flags`, `+` of primitives and spreads
of array literal `const`s. Each is what Node evaluates without running application code;
the spreads assume the built-in array iterator is not replaced and the `const` array not
changed after its definition, which the property reads of object literal `const`s already
assume ([the forms](diagnostics.md#nu0010-unsupported-package-api-or-version)).

### Swagger setup (M16)

`SwaggerModule.setup()` serves a function of the application's code, not of a request:
the OpenAPI document (`createDocument()` scans every controller and the metadata the
decorators and the compiler plugin left), its JSON and YAML text, Swagger UI's two HTML
pages, `swagger-ui-init.js` with the document inlined, and the files of swagger-ui-dist.
So the build computes all of it by running the application's own JavaScript in Node with
the installed `@nestjs/swagger`, and the binary serves the answers frozen
(`frontend/lib/swagger-capture.mjs`, runtime `packages/serve_static/swagger.rs`).

**How it works.**

1. **Reading.** The bootstrap reader (`frontend/lib/bootstrap.mjs`) accepts `new
   DocumentBuilder()....build()` as one chain, `SwaggerModule.createDocument(app, config,
   options?)` and `SwaggerModule.setup(path, app, document, options?)` whose arguments are
   known when the application is built: literals, object and array literals, module
   `const`s, the application's exported classes (`extraModels: [Owner]`). Each `setup()`
   is an operation of the bootstrap like `app.use()`: it runs where the code reaches it,
   so a `setup()` under `if (process.env.DOCS)` is computed at build and served only when
   the condition holds at startup.
2. **Emitting.** The application is emitted as `nest build` emits it with the tsc builder
   (its own TypeScript, `@nestjs/swagger`'s compiler plugin from `nest-cli.json` with its
   options as a `before` transformer) into a hidden directory beside the build output, at
   the same depth so `../package.json` and `node_modules` resolve alike. The emit equals
   real `nest build`'s for `11-swagger` (7 files) and e-invoice-eu (17 files), the
   `sourceMappingURL` comment aside; `difftest/nest-build.mjs` builds the oracle of
   difftest apps with a plugin the same way, byte-identical to `@nestjs/cli`.
3. **Running.** A child Node process loads what the entry file imports, in its order, and
   calls `NestFactory.create(AppModule, { preview: true, logger: false })`: preview mode
   scans the modules and creates no provider, runs no lifecycle hook, and refuses
   `listen()`. It replays `app.setGlobalPrefix()`, runs the application's
   `DocumentBuilder` chain, `createDocument()` and `setup()`, and records what `setup()`
   registered on Express, in order: the fixed routes, the guard middleware and the static
   mount. Each route's handler is asked what it answers through a one-route Express
   application, and the guard is probed for the methods it refuses (12.1.2 refuses every
   method for swagger-ui-dist's stock `index.html` and `LICENSE`, 12.1.3 only `GET` and
   `HEAD`: the one release difference the binary models, observed rather than looked up).
   The result goes back through a temporary file: `process.exit()` cuts a stdout pipe at
   64 KiB.
4. **Twice.** The run is made twice and the results compared byte for byte; when they
   differ (a `Date` or `Math.random()` in a decorator's argument), the build refuses at the
   `createDocument()` call: the binary would serve one run's answer forever.
5. **Packing.** swagger-ui-dist's files are concatenated into one zstd frame (level 19,
   window 2^24, Node's `zlib.zstdCompressSync`, so `check` and `build` need Node.js 22.15
   or later) with a table of each file's name, offset, size and modification time. In
   engine mode the frame travels as LIR `Program.blob`, bytes after the program's JSON and
   a NUL byte; with `--native` it is `.nest-ultrafast/src/assets.zst`, compiled in with
   `include_bytes!`.
6. **Serving.** The runtime decompresses the frame on the first request for one of the
   files (ruzstd, a pure-Rust decoder) and serves the files through `send.rs`'s virtual
   files, the same code as `app.useStaticAssets()` and `@nestjs/serve-static`: `ETag` and
   `Last-Modified` from the recorded size and time, 304, 412, 206, 416, `HEAD`, dotfiles,
   traversal. Route matching (case-insensitive, the HTML variant chosen by pathname), the
   guard, Nest's 404 and, outside the prefix, Express's are the runtime's; so is Router 2's
   `OPTIONS` answer with its `Allow` header.

**Running the application's code at build (the owner's call J4).** A build of an
application that calls `setup()` imports its modules in Node on the build machine: every
file's top-level code and every decorator runs there, as it would when Nest starts, though
no provider is created and no hook runs. That is the price of an exact document; it is
documented rather than avoided. The double run is the guard against nondeterminism the
build can see (the clock, randomness, iteration over something unordered). It cannot see
what is stable on the build machine and different where the binary runs, which is why the
reader admits only constants into `DocumentBuilder`, `createDocument()` and `setup()`, and
why the document is listed as frozen among the known differences.

**What it costs.** `difftest/apps/hello-world` with one `setup()` added, release CLI of
`8b6ce48`, Apple M5, macOS 27.2: swagger-ui-dist 5.35.0 (what `@nestjs/swagger` 12.1.3
installs) is 32 files, 12,467,151 bytes, packed into a 1,699,148-byte frame.

| Build | without `setup()` | with `setup()` | added |
| --- | ---: | ---: | ---: |
| engine | 12,587,680 B | 14,343,920 B | 1,756,240 B |
| `--native` | 1,917,344 B | 3,973,088 B | 2,055,744 B |

The scope report measured the choices on swagger-ui-dist 5.34.1 (12,155,258 bytes, what
12.1.2 installs): one solid frame wins because `swagger-ui-bundle.js` and
`swagger-ui-es-bundle.js` (1,685,697 and 1,685,451 bytes) and their maps are near
duplicates, so `zstd -22` on the whole set gives 1,671,238 bytes where `zstd -19` per file
gives 2,844,072 and `gzip -9` per file 3,302,928. Brotli 11 solid is 8% smaller (1,541,108)
but its decoder (brotli-decompressor 5.0.3) adds 181,728 bytes to a stripped binary
against ruzstd 0.8.3's 99,520 (the workspace now uses ruzstd 0.9).
Decompressing the whole set took 0.01 to 0.04 s warm (0.37 s on a cold first run).

**Rejected alternatives.**

- **Porting the generator to Rust.** `@nestjs/swagger`'s explorer, schema object factory
  and YAML/HTML builders are about 5,600 lines of `dist`, and 37 files of the package
  changed between 12.1.2 and 12.1.3 alone: a port would be re-done for every release and
  would hold both floors' behaviour. Running the installed package gets every release
  right for free, the floor included.
- **Computing the document from the frontend's own reading of the decorators.** That is
  a second implementation of the plugin's metadata, lazy `type: () => X`, and the
  scanner's rules, compared with the real one forever.
- **Serving the compressed bytes with `Content-Encoding`.** `send` always answers with the
  identity bytes and never negotiates `Accept-Encoding`; a compressed answer changes
  `Content-Length`, adds a header and changes the body, so it is not Node's answer. The
  binary decompresses and sends the original bytes.
- **Dropping the `.map` files.** They are 7.4 MB of the 12.2 MB raw (1.15 MB of the zstd
  frame), but Node serves them with 200; the binary would answer 404. Kept.
- **Embedding the files uncompressed**: about 12.5 MB per application.

**Not supported** (located `NU0006`/`NU0010`, [the list](diagnostics.md#swagger-setup)):
arguments computed at startup, a `DocumentBuilder` kept in a variable, the document read
or changed by the application or returned by a helper, function options
(`operationIdFactory`, `patchDocumentOnRequest`), `customSwaggerUiPath`, a path with
parameters, the swc and webpack builders and tsconfig `paths`, and a `setup()` after
`app.listen()` (behind Nest's router and 404 handler in Express). The swagger-ui-dist
mount follows the installed `@nestjs/platform-express` like `useStaticAssets()` (above:
`serveFiles()` from 12.7.0). Known differences: the
files' `ETag`/`Last-Modified` are those of the build machine's copy, the document is
frozen at build, and a target with a `#` fragment gets the page or file its path alone
would get ([known differences](diagnostics.md#known-differences)).

Proof: `difftest/apps/swagger-setup` (76 cases: every artifact, the assets with 304, 206,
416, 412 and `HEAD`, the guard per method, 404s inside and outside the prefix, `OPTIONS`,
a `useGlobalPrefix` setup, an env-gated one, the plugin with JSDoc comments) and
`sample-11-swagger` (22, nestjs/nest's sample) match real Nest in both modes under Node.js
26.15.0 and 22.24.0, and `swagger-setup` matches at the floors (core 12.5.0 in M16, 12.0.1 since M18; swagger
12.1.2) in both modes, the guard on `POST`/`DELETE` included.

### multer (M16)

File uploads go through `@nestjs/platform-express`'s interceptors, which call multer,
which calls busboy. All three are ported (`runtime/src/packages/multer/`): type-is decides
whether a request is multipart, busboy's parser (streamsearch's Boyer-Moore-Horspool
search, header blocks, parameters, RFC 5987 `filename*`, every limit and truncation),
multer's per-field file counts, field name and nesting limits and its `MulterError`s,
append-field's null-prototype `req.body`, Nest's `closeArrayGaps` and its
`transformException` (413, 400s, 415, busboy's 500). Files stay in memory, as multer's
memory storage keeps them: `dest` and storage engines write files or call application code
back, so they are refused. Each `FileInterceptor(...)` call is its own interceptor class,
as Nest's `mixin()` makes it, created in the controller's module with that module's
optional `MULTER_MODULE_OPTIONS`, which `MulterModule.registerAsync()` may compute from an
injected service at startup.

Releases differ inside the range (platform-express 12.6.1: `__proto__` field names
rejected, `NaN` limits defaulted; 12.7.0: nesting depth 32 to 5, NUL in file names;
common 12.7.0: `ParseFilePipe` per field), so the frontend reads the installed releases and
the runtime takes flags instead of refusing: each difference is one check or one constant.
`tests/multer.rs` compares busboy's events, bytes and endings with Node on 3,607 bodies
(3,600 generated, about half malformed) and multer plus Nest on 2,400 generated requests
at 12.5.0, 12.6.0, 12.6.1, 12.6.3, 12.7.0 and 12.7.2. busboy parses per socket read and the
binary parses the body in one read; the few malformed bodies whose outcome depends on
where a read splits are a known difference.

### file-type (M16b)

`FileTypeValidator` without `skipMagicNumbersValidation` is the one place where Nest runs
an npm package on the request's bytes: `isValid()` does `await import('file-type')` and
`fileTypeFromBuffer(file.buffer)`, and reads only `.mime` of the answer. A throw and
`undefined` give the same state and the same messages, and the type is not known until a
file arrives. So the runtime ports exactly that function and nothing around it,
`packages::file_type::detect(&[u8]) -> Option<&'static str>`
(`crates/nest-ultrafast-runtime/src/packages/file_type/`, about 2,700 lines), and only the
validator's options cross the frontend, the IR and the LIR.

- **The detector, statement by statement.** `mod.rs` is file-type 22.3.0's
  `detectConfident` and `detectImprecise` in source order, converted from `index.js`'s
  syntax tree and finished by hand where a branch does more than compare bytes (195
  `check`/`checkString` calls and 210 return sites, counts the oracle test asserts), so a
  diff against the next release is mechanical. `tokenizer.rs` is strtok3's BufferTokenizer
  (peek, read, ignore, end of stream, `mayBeLess`), `tokens.rs` token-types' reads and
  @borewit/text-codec's text (its `ascii` keeps the low seven bits, so `0xE4` reads as
  `d`), `png.rs`, `ebml.rs` and `asf.rs` the format walkers, and `zip.rs` file-type's
  `detectZip` over @tokenizer/inflate 0.6.1's walk of the local headers. The quirks are
  copied, not fixed: each detection pass compares against a zero-filled sample of 4,100
  bytes, so a check past the end of the file compares with 0 (`[0, 0, 1]` is an icon); a
  buffer of 0 or 1 byte detects nothing; a UTF-8 BOM or an ID3 tag restarts detection
  after it (at most 256 times); ZIP walks every local header, TIFF follows its IFD offsets
  and ISO 9660 is read at byte 32,769, so detection reads the whole file, not only the
  sample. file-type's limits (1,024 ZIP entries, 1 MiB per inflated entry and per
  data-descriptor scan, 512 TIFF tags, ...) are kept, and none is added.
- **gzip is a constant.** For a buffer, every failure of file-type's inner gzip probe is
  swallowed, and both of its answers (`gz`, `tar.gz`) have the mime `application/gzip`, so
  no gzip inflater is needed; the oracle test feeds it corrupt, truncated, multi-member
  and tar-holding streams.
- **The text of ZIP entries is JavaScript's.** `mimetype` and `[Content_Types].xml` are
  decoded as `new TextDecoder('utf-8')` decodes them (BOM stripped, bad sequences
  replaced), then `trim()` and `toLowerCase()` run as the runtime's own
  `String.prototype` methods (M12), with the full Unicode tables: the Kelvin sign
  lowercases to `k`, which an ASCII version would miss.
- **The inflater is a crate, behind a fuzz gate.** The ZIP reader inflates those two
  entries as `DecompressionStream('deflate-raw')` does: success means the final block was
  reached (bytes after it are accepted), more than 1 MiB of output is a limit error, and
  anything else is a failure the detector recovers from. `miniz_oxide` 0.9.1 (pure Rust,
  MIT or Apache-2.0, with `adler2`) does it, and `tests/file_type_inflate.rs` compares its
  accept, reject and output with Node on 150,000 seeded streams (zlib's levels and
  strategies, hand-built dynamic tables with incomplete and over-subscribed codes, bit
  flips, truncations, splices, junk): 0 differences under Node.js 26.15.0 and 22.24.0. A
  hand port of zlib's inflate was the fallback, had the fuzz found one.
- **Nest's side.** `packages/multer/parse_file.rs` follows `isValid()` and
  `buildErrorMessage()` in order: a file without `mimetype` is invalid, one without a
  buffer falls back or is invalid, otherwise `detect()` runs on the bytes of `file.buffer`
  (a value that is not a Buffer detects nothing, as file-type's `TypeError` does), and
  `overrideMimeType` writes the detected type into `file.mimetype`. Nest keeps the
  detected type in a per-validator `WeakMap` for `buildErrorMessage()`, which reads it only
  right after `isValid()` of the same file, so `is_valid` returns it with the verdict
  instead (`Detected::{Unset, Null, Mime}`). IR 30 / LIR 24 carry the validator's
  `regexp`, `skipMagicNumbersValidation`, `fallbackToMimetype` and `overrideMimeType`.
- **A cargo feature, like `prisma`.** The detector and `miniz_oxide` are behind the
  runtime's default feature `file-type`: the engine always has it, and a `--native` build
  turns it on only when a `ParseFilePipe` has a `FileTypeValidator` that reads the bytes
  (`translate::runtime_features`). Compiled into every native app, they had added 8 to
  15 s to each app's build in CI (65 apps: the native difftest job ran past its 45-minute
  limit). Without the feature the call is a refusal, never a silent "not detected".

The proof is `tests/file_type.rs`: file-type 22.3.0 in Node beside `detect()` on 92,543
inputs, every signature placement taken from the source's syntax tree with its
truncations, byte flips and tails of up to 40,000 bytes, structured generators per format
(ZIP entry orders, data descriptors, limits and text forms; TIFF, PNG, EBML, ASF, ID3,
BOM, ASAR, tar, ISO 9660, gzip), random and zero-heavy bytes, and real files (sample 29's
JPEG; generated PNG, APNG, GIF, PDF, MP3, MP4, WebM, docx, xlsx, epub, jar, apk, ...): 0
differences under Node.js 26.15.0 and 22.24.0. Negative controls made it fail: a sample
filled with ones, a changed BMP signature, a ZIP fallback without its scan-limit clause
and an ASCII-only `toLowerCase`. In the difftest, `sample-29-file-upload` is the official
sample again (20 cases) and `multer` covers the options (27 new cases). The engine grew by
66,736 bytes (12,922,672 before the detector was linked, at `462cbb8`, and 12,989,408 at
`6102550`; `cargo build --release -p nest-ultrafast-engine`, Apple M5).

Rejected:

- **Detecting on the first 4,100 bytes only**: wrong for ZIP, TIFF, ID3, PNG, EBML, ASF
  and ISO 9660, which read past them.
- **The Rust crates `infer` or `tree_magic`**: other signatures in another order, so other
  answers.
- **Running file-type at build time, or a generated table** (what helmet and Swagger setup
  do): the input exists only at request time, and the detector is code, not data.
- **file-type in an embedded JavaScript runtime** (`engine-js`, whose spike came out
  no-go on 2026-12-24, [design/engine-js-spike.md](design/engine-js-spike.md)): it would add about 100 MB and Rust 1.95 to the default engine for
  one function; the owner's goal is everything in Rust, so the port is the end state.
- **Refusing the deep formats** (ZIP, PNG, TIFF, ...) with a 500 at run time: every docx,
  xlsx or PNG upload would be a known difference. The work landed in that order (one commit
  refused ZIP until the next ported it), but nothing is released that way.
- **Keeping the refusal** and documenting `skipMagicNumbersValidation: true`: sample 29
  would stay refused.
- **Nest's path for a missing file-type** (a warning, then nothing detected): it needs a
  broken install, and `NU0010` at the validator is more precise.

### @nestjs/schedule (M17)

`@nestjs/schedule` 12.x runs jobs on cron 4.4.0 (`CronJob`, `CronTime`) and luxon 3.7,
both plain JavaScript over Node's timers and ICU. The runtime ports the three layers
(`crates/nest-ultrafast-runtime/src/packages/schedule/`), behind the runtime's default
cargo feature `schedule`:

- **`cron.rs`**: cron's `CronTime`, the parser with cron's exact error messages and the
  search for the next fire instant (`sendAt()`, `getNextDateFrom()`). The search does what
  cron does, field by field on a "fake UTC" luxon `DateTime` of the start's wall-clock
  fields, then reads it back in the job's zone with luxon's `fixOffset` (whose first guess
  is the zone's offset *now*: chained fire instants around a fall-back can go backward in
  Node, and do so here) and applies cron's DST fix-ups for skipped and repeated times.
- **`zone.rs`**: the part of luxon's zone arithmetic cron needs, the offset of a zone at an
  instant and the resolution of a wall-clock time, over the IANA database that jiff-tzdb
  bundles (jiff with only its `alloc` feature: never the system's zoneinfo, which can
  differ from Node's ICU data). jiff-tzdb is pinned exactly to the tz release of the oracle
  Node's ICU (`=0.1.9`, 2026e; 0.1.10 is already 2026f, which Node 22.24.0 and 26.15.0
  lack). ICU accepts about 41 ids tzdb lacks (`PST`, `SystemV/*`, two dropped names) and
  offset ids (`+09:00`): those are refused, never called invalid, since Node would run them.
- **`job.rs` and `mod.rs`**: cron's `CronJob` as the orchestrator makes it (one
  `setTimeout` to the next instant, re-armed on each tick; a timer that fires early by the
  wall clock re-arms for the rest; a missed deadline prints cron's `console.warn` line and
  fires within `threshold` or skips; `waitForCompletion` skips ticks while the callback
  runs and makes `stop()` wait), `SchedulerRegistry` (its `cronJobs` is a `Map` the
  application can hold), and Nest's explorer and orchestrator in one: in `onModuleInit` it
  walks the controllers, then the providers (aliases left out, as 12.0.4 does), each
  instance's scheduled methods in declaration order, and registers them by name (the
  decorator's, else a random UUID; an interval's or timeout's empty name stays `''`); in
  `onApplicationBootstrap` it mounts the timeouts, then the intervals, then the cron jobs;
  in `beforeApplicationShutdown` it clears the timers and stops every cron job, waiting for
  `waitForCompletion` jobs that run. Each tick calls Nest's wrapper, `try { await
  instance[method](...) } catch (e) { logger.error(e) }` with `Logger('Scheduler')`, so a
  throw is logged as Nest logs it and stops nothing.

The frontend (`frontend/lib/packages/schedule.mjs`) folds each decorator's arguments to
constants (`literal(..., { fold: true })` in `packages/values.mjs`: `CronExpression.X`,
`const`s, templates, arithmetic) and asks the application's own cron, the copy
@nestjs/schedule loads, the question Node would ask at mount (`CronJob.from()` and
`sendAt()` with the same arguments): what cron rejects is a located `NU0010` quoting its
message ([diagnostics.md](diagnostics.md#nestjsschedule-and-nestjsthrottler-m17)). The
translator (`packages/schedule.rs`) lists the scheduled methods as the package's data
(LIR 25); the runtime finds their instances in the container at run time, as Nest's
`DiscoveryService` does. `codegen.rs runtime_features` turns `schedule` on for a
`--native` build only when the program uses the package, like `prisma` and `file-type`;
the engine always has it.

The proof is in two parts. `tests/cron.rs` compares `cron.rs` and `zone.rs` with cron and
luxon in Node: 158,060 generated cases of an expression, a zone and a start (every
expression the corpus and `CronExpression` use, random and fuzzed expressions, starts
around every DST change of 2015 to 2036 in 23 zones with 30-minute, 45-minute, two-hour,
negative and midnight changes, `utcOffset`s, invalid zones), each with cron's error or
three chained fire instants (346,276 equal), luxon's offsets of every bundled zone at each
transition of 1970 to 2100 (400,700), the process zone under 8 `TZ` values, and the
bundled tz release against `process.versions.tz`; equal under Node.js 26.15.0 and 22.24.0
(M17 b1; about 1 min, Node evaluating in worker threads). Breaking the DST gap, the
ambiguous-time guess, the fall-back fix-up or step parsing made 3,138 to 12,480 cases
differ. Timed behaviour is compared by `difftest/schedule.mjs`, which starts real Nest and
the binary at the same wall-clock instant and compares the lines the jobs write
([difftest.md](difftest.md#scheduled-jobs-difftestschedulemjs)); the registry's
answers are ordinary HTTP cases (`difftest/apps/schedule`).

Rejected:

- **A clock the binary could be told to fake** for DST tests in the difftest (owner
  decision): a test-only path in the product. DST is proven on the pure functions instead,
  against Node.
- **The system's zoneinfo** (`/usr/share/zoneinfo`, jiff's default): another tz release
  than Node's ICU on most machines, so other offsets for recently changed zones.
- **jiff with its default features**: the M17 scope measured +545,584 B on a hello binary;
  with `alloc` only the engine grew by 569,072 B for the whole package (below), of which
  the tz data is 206,788 B.
- **Running cron's JavaScript** in an embedded engine (the `engine-js` spike, no-go on
  2026-12-24): the long-term goal is everything in Rust, and the port is about 1,800 lines (`cron.rs`, `zone.rs`, `job.rs`, `mod.rs`).
- **Jobs made at run time** (`new CronJob()`, `addCronJob()`, `addInterval()`,
  `addTimeout()`, `nextDate()`'s luxon `DateTime`) in M17: they needed cron's and luxon's
  objects as application values; they came with M17b (owner decision, next section).

### cron releases and jobs made at run time (M17b)

M17b's scope report found the dynamic API in 8 real apps (50 static sites) but only 4
visible diagnostics, and the owner chose it together with Node's timer globals (decision D1,
2026-12-22), which share its machinery. The layers:

- **Frontend.** The package registry gained `newables` (`new X(...)`), `statics`
  (`X.from(...)`) and getter `properties` on `objects`. `packages/cron.mjs` (specifier `cron`)
  reads `new CronJob(...)` positionally and `CronJob.from({ ... })` by name, compiles `onTick`
  as a function value (above, *Functions that outlive their call*) and refuses `onComplete`,
  `context` and `errorHandler` other than `null`/`undefined`, a command as `onTick` and a
  `Date`/`DateTime` time; each object is the package call `cron.job`, `cron.from` or
  `cron.time` whose first two arguments are the installed release's switches.
  `packages/luxon.mjs` describes the `DateTime` object (six methods) through `@types/luxon`'s
  declarations; luxon itself is not an application package. `schedule.mjs` lifts the refusal of
  `import ... from 'cron'` and accepts `addCronJob`/`addInterval`/`addTimeout` and
  `getInterval`/`getTimeout`.
- **Release switches.** cron 4.4.0, 4.4.1 and 4.4.2 differ only in `time.js`'s DST fix-ups
  (4.4.1: a job after a repeated hour no longer also runs in it; 4.4.2: no double daily run at
  a southern spring-forward jump; 128 and 32 of 350,400 generated cases). `versions.mjs` lists
  them as `MODELLED_IN.cronRepeatedHour` and `cronSouthernJump`, and `cronReleaseOf(dir)`
  computes them from the cron copy each job's code loads; the runtime's `CronRelease {
  repeated_hour_fix, southern_jump_fix }` travels with each `CronTime`, never in the
  process-wide `releases` record, because one application can load two copies (bookorbit's
  override puts 4.4.2 under `@nestjs/schedule`, and an application's own cron can differ from
  schedule's). Decorator jobs carry it in LIR `schedule::Kind::Cron.release`.
- **Runtime.** `job.rs` constructs `CronJob`/`CronTime` as cron does (its constructor order of
  errors; an `onTick` throw printed by cron's own `console.error('[Cron] error in callback',
  e)`), `datetime.rs` is the luxon subset (`toISO` writes `Z` only for a fixed zero offset; a
  zoneless `CronTime` uses ICU's name of `TZ`, which renames 148 bundled ids), and
  `js/node.rs` holds a `DateTime` as an immutable value with its ISO text and time value
  computed when it is made (`toJSON`, templates and `+` read them). The registry stores the
  `Timeout` object itself (so `getInterval()` returns it) and cancels it through
  `timers::clear`; run-time entries stop at shutdown in Nest's order. The engine maps the
  LIR release into `.with_release(...)`; `--native` turns the `schedule` feature on for an app
  whose only schedule use is `cron.*`.
- **Decorator arguments from the environment.** LIR `schedule::Text` is `Constant(String)` or
  `Env(EnvText)`, untagged so constants serialize as before; the runtime reads the variable
  when the orchestrator mounts the job and builds the time with `CronTime::new` (so a value
  cron rejects fails the start as in Node). Package runtime code cannot reach
  `Program.scope` (the engine's VM and the native `static SCOPE` are not visible from
  `packages/*`), so the build passes a description of the read, not a scope slot. Exact only
  as long as the application's own code does not assign `process.env` unseen (translated code
  refuses such an assignment, and since 0.15.0 so does the code
  every other file runs when it loads, decorators and unread built-in calls such as
  `Object.assign(process.env, ..)` included, which were not run before; since `31fb6a2` by
  default-deny, so `??=`, a destructured `assign` and an aliased decorator are refused too);
  a package's code at load time, the application's code that JavaScript calls implicitly
  there (a setter, a conversion) and the forms the best-effort check still takes as pure stay
  [known differences](diagnostics.md#known-differences). Next to
  `@nestjs/config`, whose files load partway through Node's file loading, the forms are
  refused.

Rejected:

- **The whole cron 4.x major** (16 releases): 4.2.0 rewrote `time.js` (225 changed lines) and
  luxon floats `~3.5` to `~3.7` across them; the owner chose the exact list (decision D2),
  older releases refused with the version message.
- **A version number the runtime compares**, or the switches in the process-wide `releases`
  record: the first repeats M18's rejected design, the second cannot describe two cron copies
  in one application.
- **All of luxon, or luxon as an application package.** cron's results need six methods; the
  five corpus apps that import luxon call its own parsers and formatters (`DateTime.fromISO`,
  `fromJSDate`, `fromFormat`, `now`), a second library port with locale formatting. Listing
  luxon as supported would also hide those apps' blockers in the corpus tables.
- **A plain `Date` instead of a `DateTime`**: it has no `toISO()`, and its ISO text is always
  UTC where luxon writes the job's offset.
- **cron's and luxon's JavaScript in an embedded engine**: the engine-js spike came out
  no-go (2026-12-24), and the goal stays everything in Rust.

The proof: `tests/cron.rs` runs the port against the three cron copies in Node (the root's
cron 4.4.0 and the npm aliases `cron-4.4.1` and `cron-4.4.2` in the root `package.json`, a
missing copy failing the test): the M17 cases against 4.4.0, the DST cases and a grid of 12
zones, 10 expressions and every 6 hours of 2026 (175,200 cases) against each copy with its own
switches and with the others' (which must differ), 31 constructions under five `TZ`s, about
2,000 `DateTime`s in four process zones and every bundled zone's ICU name; with the switches
broken, 1,208 and 244 cases of 4.4.1 and 4.4.2 differ. `difftest/apps/schedule-dynamic` (18
cases) and `schedule-cron-442` (3, its own cron 4.4.2) compare the HTTP answers, and two
`difftest/schedule.mjs` scenarios the `[Cron] error in callback` lines and the registry at
`SIGTERM`.

### @nestjs/throttler (M17)

`ThrottlerGuard` is mostly calls on `this`: `canActivate` asks `this.shouldSkip()`, then per
throttler `this.getTracker()`, `this.generateKey()`, the storage's `increment()`, and on a
block `this.throwThrottlingException()`. Applications extend it and override exactly those
methods. So the frontend (`frontend/lib/packages/throttler.mjs`) writes the guard as code of
the application's class (`classBases`, like passport's `AuthGuard`): an application class
that extends it gets its overrides called through `this`, and `super.canActivate(context)`
or `super.getTracker(req)` reach the package's code. That code reaches the package's logic
through `Op::Package` (`throttler.*` in `crates/nest-ultrafast-runtime/src/packages/
throttler/mod.rs`): the throttlers sorted by `ttl`, the route's `@Throttle()`/`@SkipThrottle()`
metadata, the default tracker, the sha256 key, the `X-RateLimit-*` and `Retry-After` headers,
the error message and `ThrottlerException` (429). Headers set before the throw stay on the
429 reply, as Express keeps them (`dispatch.rs`/`exception.rs`). The module's options are the
application's value (`forRoot()`'s argument a `useValue`, `forRootAsync()`'s factory a
`useFactory`), read by the guard on each request, as the package reads them; the in-memory
`ThrottlerStorageService` is a container factory (`storage.rs`, one per module, LIR 25).
Translate (`packages/throttler.rs`) makes `ThrottlerModule` global and provides and exports
the options and `ThrottlerStorage`.

What changed inside 6.x is reproduced for the installed release, read at build: the
default tracker (`req.ip`, `normalizeIp()` from 6.7.0, NAT64 from 6.8.0; `ip.rs`, checked on
73 addresses generated from the real `ip.js` of 6.7.1 and 6.8.0), the block order (6.8.0),
`toNumber()`/`??` (6.7.1; below it, a value that is not a positive number is refused). The
storage keeps expiry times as 6.7.1 and later do, also under 6.6.0 and 6.7.0, which use one
timer per hit: the same answers except for a request that lands within a busy event loop's
delay of a window's end ([diagnostics.md](diagnostics.md#known-differences)).

Rejected:

- **The guard as a runtime enhancer** with fixed behaviour: subclasses that override
  `getTracker` or `throwThrottlingException` (the corpus's common form) would need a hook per
  method; written as class code, they need nothing.
- **Redis and application storages** (`@nest-lab/throttler-storage-redis`, a class that
  implements `ThrottlerStorage`): a server the binary does not reach, or application code
  the guard would call with the package's arguments; refused (owner decision).
- **Per-hit timers for 6.6.0 and 6.7.0**: a timer per request for a difference only a late
  event loop shows.

### @nestjs/jwt

`@nestjs/jwt` (`>=12.0.5 <13.0.0`, M11) is a thin service over jsonwebtoken, so the
package module is small and the work is in the runtime's port of jsonwebtoken 9
(`crates/nest-ultrafast-runtime/src/packages/jwt/`, `hmac` and `sha2` from RustCrypto).
`JwtModule.register(options)` becomes a module whose `JWT_MODULE_OPTIONS` is the options
object as a `useValue` of the application, and `registerAsync()`'s factory a `useFactory`
provider with the call's `imports` and `inject`, so the core lowers and wires them like
the application's own (Nest's resolution errors included). `JwtService` reads the options
on every call, as the package does (`mergeJwtOptions`, the secret's precedence).

The port reproduces jsonwebtoken in its order of checks, because the order decides which
error wins: the header (`alg, typ, kid`, as latin1), the payload's claims (the
application's keys, then `iat`, `nbf`, `exp`, `aud`, `iss`, `sub`, `jti`), `expiresIn` and
`notBefore` strings through a port of `ms` 2.1.3 (a matcher of its regular expression),
every error message, the `TypeError`s V8 raises on its code paths, and the `SyntaxError`
of `JSON.parse` for a payload that is not JSON under a `typ: JWT` header.
`crates/nest-ultrafast-runtime/tests/jwt.rs` compares it with jsonwebtoken and ms in Node:
68 sign cases, 8,568 verify combinations, decode, 710 `ms` strings. Only HMAC is supported
(HS256, HS384, HS512): an RS/ES/PS algorithm with a string secret gives jsonwebtoken's own
error, and a real key (a PEM string, a `KeyObject`), `secretOrKeyProvider`, a non-UTF-8
`encoding` or an algorithm whose case jwa 1 and jwa 2 read differently is refused at run
time ([known differences](diagnostics.md#known-differences)). jsonwebtoken 9.0.2 (jws 3,
jwa 1) is in the range too: its `sign.js`, `verify.js` and `decode.js` are those of 9.0.3,
and `node scripts/ci/drift.mjs --mode both --pin jsonwebtoken@9.0.2` matched every
difftest app in both modes (run during the jwt slice; the one difference it found, jwa 1
reading the algorithm's case loosely, is the refusal above, `1075189`). Rejected: running jsonwebtoken itself in an embedded
JavaScript engine (the [interop spike](design/js-interop-spike.md): 4 to 19 times slower
than Node per call, and the binary would carry the engine for one package).

The difftest compares tokens by verifying them, not by masking them
([difftest.md](difftest.md#json-web-tokens)).

### @nestjs/passport

`@nestjs/passport` (`>=12.0.2 <13.0.0`, M11) with passport 0.7, passport-jwt 4 and
passport-local 1 is different in kind: the application does not call the package, it
extends it. `class JwtStrategy extends PassportStrategy(Strategy, 'jwt')` and `class
JwtAuthGuard extends AuthGuard('jwt')` are classes of the application whose base is a
mixin the package makes at run time. The frontend reads such a class like any class of
the application (M10's inheritance) and lets the package's reader (`bases`) supply the
base's part as IR:

- **Strategy.** The constructor's code before `super(...)` runs as written; `super(options)`
  becomes `passport.strategy(kind, name, options)`, with `jwtFromRequest` turned into the
  list of extractors the build read (`ExtractJwt.*`, also inside `fromExtractors`). The
  runtime checks the options in passport-jwt's order (its constructor `TypeError`s, which
  fail the start as in Nest) and registers the instance under its name once the container
  has made it (`di::when_constructed`: Nest's mixin calls `passport.use(name, this)` in its
  constructor). The last registration of a name wins, as in passport.
- **Guard.** The build adds hidden methods `#passport:AuthGuard.canActivate` and
  `#passport:AuthGuard.handleRequest` (the default: `if (err || !user) throw err || new
  UnauthorizedException()`), plus `canActivate`/`handleRequest` unless the class has its
  own; `super.canActivate(context)` calls the hidden one. It authenticates with
  `passport.authenticate(name, request)`: the extractors (the auth-header expression
  `(\S+)\s+(\S+)` with JavaScript's `\s`, the scheme compared case-insensitively),
  jsonwebtoken's `verify` from the port above, the application's `validate()` called by
  name and awaited, passport-local's field lookup (body, then query); then `request.authInfo`,
  the application's or the default `handleRequest(err, user, info, context, status)` and
  `request.user`. `@UseGuards(AuthGuard('x'))` is one synthetic guard class per name, as
  Nest memoizes the mixin.

This needed one new generic node rather than per-package code in each backend: IR
`Expr::Package { function, args }` (IR 20) lowers to LIR `Op::Package` (LIR 14), which the
VM and the generated Rust both turn into `packages::call("passport.authenticate", args)`.
The core still names no package; adding a package that is extended this way adds a
`bases` reader and runtime functions, no new op. Rejected: copying passport's code path
into each backend (two implementations of one behaviour to keep equal), and translating
passport's and passport-jwt's JavaScript as application code (they use the request object,
callbacks and Node's `url` module far beyond the subset). What stays a diagnostic:
other strategies (OAuth, API keys), `AuthGuard()` without a name and `AuthGuard([...])`,
`PassportModule.registerAsync()`, replacing `getRequest()` and friends, and reading
`handleRequest`'s `context` ([diagnostics.md](diagnostics.md#nu0010-unsupported-package-api-or-version)).

### @nestjs/typeorm and Postgres (M13)

`@nestjs/typeorm` (`>=12.0.3 <13.0.0`) is the first package whose behaviour is mostly
outside the process: what TypeORM sends to the database and what it makes of the replies.
"Exactly like Nest on Node" therefore has three parts here: the responses, every message
the server receives, and what the tables hold afterwards. The binary reproduces all three
with two layers of its own, and the difftest checks all three.

**1. A Postgres client that is node-pg** (`runtime/src/pg/`). TypeORM's postgres driver
runs on node-pg (`pg`), so the client reproduces node-pg 8.23.1 rather than speaking
Postgres in some other valid way:

- **Wire** (`pg/wire.rs`): protocol 3.0 over TCP, no TLS (a TLS option is refused before
  anything connects). The startup message carries `user`, `database` and node-pg's
  `client_encoding: UTF8`; authentication is trust, cleartext, MD5 or SCRAM-SHA-256
  (node-pg's `sasl.js`). A query without parameters (none, `[]`, or empty text) is one
  simple `Query`; with parameters it is node-pg's extended sequence: `Parse` (unnamed, no
  parameter types), `Bind` (text values, a `Buffer` in binary, `null`/`undefined` as
  NULL), `Describe` of the portal, `Execute` without a row limit, `Sync`.
- **Values** (`pg/types.rs`): results in text format through ports of pg-types 2.2.0's
  default parsers (`int8` and `numeric` stay strings, `numeric[]` become numbers, dates,
  JSON, `bytea` as a `Buffer`, arrays by a port of postgres-array, timestamps by a port of
  postgres-date with years 0 to 99, BC and infinity), and parameters through node-pg's
  `prepareValue` (arrays as array literals, plain objects as `JSON.stringify`, a `Date`
  in UTC as `dateToString` writes it).
- **Pool** (`pg/mod.rs`): pg-pool 3: connections opened lazily up to `max` (10), the most
  recently released idle connection reused first, an idle one closed after 10 s, `end()`
  closing every idle one (`Terminate`) when the application shuts down.
- **I/O.** The client runs on the runtime's one tokio runtime (`io.rs`, above): a query's
  network part runs without the realm and its reply comes back as one event-loop
  callback, so other requests run while one waits for the server, as on Node.
- **Order.** Queries started together (`Promise.all` of methods) that share a connection
  are observable by their order: which insert gets which id. Node sends them in the order
  of the calls and continues in the order of the replies, on one thread. Here the network
  part runs on several, so three rules keep that order: `io::spawn()` runs the work up to
  its first wait before it returns, so each query is in the pool's or the transaction's
  queue before the next one starts; completions run in the order the work ended, whichever
  thread gets the realm first; and a reply is read one turn after its query was sent even
  when it is already there, so a Prisma `join`'s other children are queued before the
  first child's own children ask for the connection. The first rule needs only the
  connection: the work leaves the caller before it writes to the socket (`io::started()`),
  since a write with the realm held keeps every other request's JavaScript waiting (0.17.1
  did that, and an INSERT route served 12 to 15% fewer requests per second). Queries on
  different connections have no order to keep: on Node, too, the server decides. Running the client on one thread
  would give the same order, but every query's encoding and decoding would then share it.

**2. TypeORM's SQL, ported** (`runtime/src/packages/typeorm/`). The frontend reads the
entity classes at build time (`frontend/lib/packages/typeorm.mjs`: tables, columns, types,
defaults, primary and date columns, relations and join columns, with TypeORM's naming
strategy) and hands that metadata to the runtime as the data source's factory data; the
runtime then builds statements as TypeORM's own code does:

- **Startup** (`mod.rs`): `new DataSource(options).initialize()` for the postgres driver:
  one connection taken and released, `SELECT version()`, `SELECT * FROM
  current_database()` when no database is named, `SELECT * FROM current_schema()`, and
  `afterConnect()` (`CREATE EXTENSION IF NOT EXISTS "uuid-ossp"` when an entity has a
  uuid-generated column). Options the runtime does not reproduce are refused before
  anything connects, naming the option.
- **Finds** (`find.rs`, `entity.rs`): the `SelectQueryBuilder` statement TypeORM builds for
  find options without joins (its select list and `"Alias"."col" AS "Alias_col"`
  aliases, the parenthesization of `buildWhere`, `$n` in order of appearance, `ORDER BY`
  through the selection alias, `LIMIT`/`OFFSET`, `COUNT(1) AS "cnt"`, the `EXISTS` form),
  and hydration as `RawSqlResultsToEntityTransformer` does it: rows grouped by primary key,
  entities made with `Object.create(prototype)` holding only the selected columns, no
  entity when every selected value is null.
- **Writes** (`persist.rs`): `save()` holds one pooled connection for its whole sequence:
  with a primary key it loads the row (`SELECT ... WHERE "Alias"."id" = $1`), computes
  the changed columns as `SubjectChangedColumnsComputer` does (dates, timestamps and JSON
  compared TypeORM's way), sends nothing when nothing changed, and otherwise `START
  TRANSACTION`, an `INSERT ... RETURNING` or `UPDATE ... RETURNING` of the generated,
  default and date columns, and `COMMIT` (`ROLLBACK` and a `QueryFailedError` on failure),
  then merges the returned values into the same object. `insert()`, `update()` and
  `delete()` send one statement without a transaction and return TypeORM's result objects.
- **Migrations** (`migrate.rs`): with `migrationsRun`, after `afterConnect()` and on one
  query runner: `hasTable` for `migrations`, `CREATE TABLE "migrations"` if it is missing,
  `SELECT * FROM "migrations" "migrations" ORDER BY "id" DESC`, the pending migrations
  by name sorted by timestamp, then one transaction with each `up()` statement followed by
  `INSERT INTO "migrations"("timestamp", "name") VALUES ($1, $2)`, and `COMMIT`. The
  migration classes are read at build time: `up()` must be `await
  queryRunner.query('<SQL>')` statements, and `join(__dirname, '<glob>')` is resolved
  against the compiled paths of the program's files.
- **Query builders** (`qb.rs`): ports of `createSelectExpression`,
  `buildEscapedEntityColumnSelects`, `createJoinExpression`, `createWhereExpression`,
  `createOrderByExpression`, `createLimitOffsetExpression` and
  `replacePropertyNamesForTheWholeQuery` (a character-level port of its regular
  expression, unit-tested against TypeORM 1.1.3's output on Node), the postgres driver's
  `escapeQueryWithParameters` (`:name` and `:...list`), and the two-query form of
  `skip`/`take` with joins (`SELECT DISTINCT "distinctAlias"...`, then the page's ids).
  A builder is a runtime object holding TypeORM's expression map; each method is an IR
  `package` call (`typeorm.qb`), so no new IR or LIR node was needed (IR 22, LIR 16).

**Versions.** The corpus installs both majors (scrape-dojo 0.3.31, pwa-rss-reader 1.1.3),
so the range is `>=0.3.31 <0.4.0` or `>=1.1.3 <2.0.0`, with pg `>=8.21.0 <9.0.0` (with
scrape-dojo's pg 8.21.0 installed, the binary matched the Node oracle on
`orm-typeorm-basic` and `orm-typeorm-read`). Every slice ran its apps' Node oracle with
0.3.31 as well (a copy outside the repository, since npm workspaces hoist one typeorm for
all apps) and diffed the responses and statement logs with 1.1.3's: those of
`orm-typeorm-basic` and `orm-typeorm-root` were line-identical, and the binary built
against 0.3.31 matched it on `orm-typeorm-read`, `-write`, `-migrate` and `-qb` in pair
runs. The differences found, each followed by the installed major:

| Form | TypeORM 1.1.3 | TypeORM 0.3.31 |
| --- | --- | --- |
| An `undefined` or `null` value in a `where` | throws a `TypeORMError` | leaves the condition out |
| `whereInIds()` of one id (the row `save()` loads and updates, `update(id)`, `delete(id)`) | `"id" = $1` | `"id" IN ($1)` |
| `hasTable()` before migrations | parameters (`Parse`/`Bind`) | the names written into a simple query |
| Columns a builder's `select()` names | in the order they were named | in the entity's column order |
| `ORDER BY` of a selection's alias in a builder | quoted | unquoted |

Joins from a joined alias differ too (1.x nests them, 0.3.x lists them flat); they are
refused in both until that split is built.

**The test oracle.** A response can match while the database got something else: another
statement, a missing transaction, an extra column written. So a database app's difftest
compares three things ([difftest.md](difftest.md#a-database)): the responses, the
**statement log** (every message each side's client sent, recorded by a proxy between it
and the server, per connection in order: startup parameters, `Query`, `Parse`/`Bind` with
their values, `Describe`, `Execute`, `Sync`, `Close`, `Terminate`) and a **dump of the
tables** after both servers stopped. One PostgreSQL 18.7 (npm `embedded-postgres`, pinned
exactly) runs per difftest run; each app's seeded template database is cloned once per
side, so the two servers start from the same rows and cannot see each other's writes.
Values the server's clock writes (`DEFAULT now()`, `CURRENT_TIMESTAMP`) are masked by
name, in the dump and per case; nothing else is relaxed. Several negative controls failed
only the statement log: `Describe` of the statement instead of the portal, `BEGIN` for
`START TRANSACTION`, `COUNT(*)` for `COUNT(1)`, a `WHERE` without TypeORM's outer
parentheses.

Rejected:

- **Running Node and TypeORM beside the binary** and sending it the queries. The binary
  would need Node at run time (a Node single-executable application was measured at
  148 MB in the [interop spike](design/js-interop-spike.md)), two processes would share
  one application's state, and it would no longer be one file that starts in
  milliseconds.
- **A general-purpose Rust client** (`tokio-postgres`, `sqlx`) under the ported SQL. It
  prepares statements and reads values its own way, so the server would see other
  messages and the application other values (an `int8` as a number, a `Date` read with
  another rule) than with node-pg; the port is node-pg's choices, checked by the
  statement log.
- **Postgres from Docker or GitHub Actions' `services`.** Docker's daemon is not there on
  every development machine, and a CI service would make local runs and CI use two
  different servers. `embedded-postgres` gives the same PostgreSQL binaries everywhere,
  from the npm cache, offline (in the M13 spike: `initdb` about 0.4 s, start about 30 ms,
  a template clone 32 to 44 ms on an Apple M5).
- **Comparing responses only**: the controls above would have passed.
- **Prisma through its WebAssembly query compiler**, the form Prisma 7 ships. The binary
  would need a WebAssembly engine, and the client's own TypeScript (its parameterization
  changes the SQL) would still have to be ported. Prisma's compiler crate links natively
  instead and gave byte-identical plans to the shipped WebAssembly in the spike (12 of 12);
  M14 took that road ([below](#prisma-7-m14)).

What stays a diagnostic or a logged 500 is listed in
[diagnostics.md](diagnostics.md#nu0010-unsupported-package-api-or-version) and its
[known differences](diagnostics.md#known-differences): other drivers and TLS, relations
loaded with an entity and cascades, `transaction()`, column transformers,
`DataSource.getRepository()`, an unreachable database at startup (refused at once where
@nestjs/typeorm retries), and local-time dates outside UTC.

### Prisma 7 (M14)

Prisma 7.10.1's client (`@prisma/client` with the prisma-client-js generator and
`@prisma/adapter-pg`) does three things in Node: its TypeScript turns a call like
`prisma.user.findMany({ where, include })` into a JSON query and parameterizes it, the
query compiler (Rust, shipped as WebAssembly in the generated client) compiles that into a
plan of SQL statements and record operations, and the TypeScript interpreter runs the plan
on adapter-pg, which runs node-pg. The binary keeps that division: the compiler is
Prisma's own crate, and everything around it is a port of the 7.10.1 client, checked like
TypeORM's port by the responses, every statement and the tables afterwards.

**The owner's decision (2026-12-16).** The M13 spike linked the `query-compiler` crate of
prisma-engines natively and got byte-identical plans to the shipped WebAssembly (12 of
12), but the crate raises the Rust version nest-ultrafast builds with and makes the engine
bigger, which are the owner's to accept. He chose the crate in the engine and accepted
both costs, measured in M14:

- **Rust 1.88 → 1.89.** The spike's estimate was 1.97 (1.88 failed in `psl-core`). With
  Cargo.lock's versions, `cargo +1.x check --workspace --all-targets --locked
  --ignore-rust-version` passed on 1.97, 1.96, 1.92, 1.90 and 1.89 and failed on 1.88
  (`uuid` 1.29.3 calls `eq_ignore_ascii_case` in a `const fn`, which 1.88 does not allow).
  `rust-version` is `1.89`, and CI's `rust-version (1.89)` job checks the workspace and
  the runtime without its default features on exactly that toolchain.
- **Engine 4,771,552 → 12,093,904 bytes** (+7.3 MB; clean `cargo build --release --locked
  -p nest-ultrafast-engine` on an Apple M5, 0.7.0 against `9bd2716`, M14's final code; at
  P1, `15055ec`, it was 11,676,336). Every engine-mode binary carries it, whether the app
  uses Prisma or not.
- **Cargo.lock +145 packages**, none of the existing ones changed. The crates come from
  GitHub at the pinned revision (prisma-engines is not on crates.io); there is no OpenSSL,
  TLS or other C library among them, only the `psm` stack-switching assembly that `cc`
  builds for the target (the musl Docker build in CI covers it). One side effect: they turn
  on `serde_json`'s `preserve_order` for the whole workspace, so code that relied on
  `serde_json::Map` iterating in key order now sorts itself (the CLI's platform table).

**The crate.** The workspace depends on `query-compiler`, `psl`, `schema`, `query-core`,
`request-handlers` and `quaint` at prisma-engines `d1b3f377ca835d73fd50954a5e22128b9ebdd6b8`,
the `engineVersion` of the 7.10.1 generated client, with `default-features = false` and
only `postgresql` (no driver, no TLS, no network: the compiler only plans).
`packages/prisma/compiler.rs` sets it up as the WebAssembly build's `QueryCompiler` does
(the schema parsed without validation, the Postgres connection info, `supportsRelationJoins`
as adapter-pg reports it, schema `public`) and hands out the plan as the JSON the
TypeScript interpreter reads from WebAssembly, since the plan's Rust types are partly
private to the crate.

**The frontend.** `frontend/lib/packages/prisma.mjs` reads the generated client's `config`
from `node_modules/.prisma/client/index.js` with the TypeScript parser: `clientVersion`
(7.10.1), `engineVersion` (`d1b3f37`), `activeProvider` (`postgresql`), no preview
features, and the three things the runtime needs, the inline schema, the runtime data model
and the parameterization schema, passed to the runtime as factory data. It adds registry
hooks the core asks without naming Prisma: `classBases` (a class that `extends
PrismaClient`, a base named by an identifier rather than a call), `declares(file)` (the
generated `.d.ts` files count as `@prisma/client`'s), `memberCall` (model delegates,
`$connect`, `$transaction`, raw SQL), `taggedTemplate` (`` $queryRaw`...` ``) and `errors`
(`Prisma.PrismaClientKnownRequestError`). A query must be awaited where it is called, or
returned by an async function, because a PrismaPromise is lazy: Prisma runs nothing until
it is awaited, so a query left in `Promise.all([...])` or a variable is refused where it is
written.

**The runtime** (`runtime/src/packages/prisma/`, about 5,200 lines), one `io::spawn` per
query, as a TypeORM query:

1. `client.rs`: `serializeJsonQuery` ported (the action map, `count` as an aggregate with
   `_count._all` unpacked, implicit selections, `select`/`include`/`omit` resolved against
   the runtime data model, `undefined` skipped, `Date` as a tagged DateTime) and the
   result deserialized back (DateTime to `Date`, Json parsed, enums, Decimal as Prisma's
   `Decimal`, Bytes as a `Uint8Array`).
2. `graph.rs` and `parameterize.rs`: the client's parameterization ported. It replaces the
   query's values by placeholders before compiling, using the parameterization schema
   (a string table and a varuint graph in base64url) to know which values may be
   parameters and of which type. This must be ported, not skipped: compiling the literal
   query gives other SQL (a negative control compiled the literal request and the
   statement log failed on `ILIKE ('%' || $1 || '%')` against Prisma's `ILIKE $1`). Plans
   are cached by the parameterized query, as the client caches them.
3. `compiler.rs`: the crate, as above.
4. `plan.rs` and `records.rs`: the plan interpreter ported (`query`, `execute`, `join`,
   `process` with distinct, pagination and reverse, `dataMap`, `validate`, `if`,
   `transaction`, `initializeRecord`, `mapRecord`, `diff`, ...). Statements are rendered
   as the client renders them (`$n` numbering, parameter tuples, chunks refused above
   32,766 parameters). A `join`'s children start together as `Promise.all` starts them, so
   with a pool of several connections the statements land on the connections in Node's
   order. Operations the interpreter does not run are refused before any statement.
5. `adapter.rs`: adapter-pg ported over the runtime's node-pg client: one pooled connection
   per statement, `mapArg` (a `Date` as UTC `YYYY-MM-DD HH:MM:SS[.mmm]`, numbers as JS
   prints them) and its custom parsers over pg-types' defaults (numeric, dates, times and
   json as text, timestamptz offsets normalized), and `convertDriverError`, which with the
   data rules makes `PrismaClientKnownRequestError`'s codes and meta (P2002, P2003, P2025,
   ...).
6. `generators.rs`: the client's value generators: `now()` (one instant per query, also
   `@updatedAt`), `uuid()` v4 and v7, `cuid()` (@bugsnag/cuid's v1 with its per-process
   counter and pid/host fingerprint).
7. `transaction.rs`: interactive transactions (`_transactionWithCallback`, the transaction
   manager, adapter-pg's `startTransaction`): `BEGIN` (and the isolation level) on one
   pooled connection raced against `maxWait`, the callback with `tx`, `COMMIT` or
   `ROLLBACK`, the `timeout` timer, P2028 after either.

**Exactly 7.10.1, and not Prisma 6.** The compiler is one engine hash and the port is one
client release, and every Prisma release ships its own engine whose plans may differ, so
`@prisma/client`, `prisma`, `@prisma/adapter-pg` and the generated client are exactly
7.10.1 (with mime-types, mime-db and, since M16b, file-type the only exact pins; [version
policy](#version-policy)). A newer 7.x means a new pin, a new engine revision and a diff of
the client's TypeScript. Prisma 6 and 5 have no query compiler: they run a different Rust
engine (the library engine, `c2990dc` for 6.19.3) that executes queries itself, so their
generated client is refused with `NU0010` naming the version (openclockwork).

**The `prisma` cargo feature, for `--native` only.** With the crates in the runtime, every
`--native` app compiled them, whether it used Prisma or not: a cold release build of
`hello-world`'s generated project went from 18 s to 65 s (Apple M5, other builds running
beside it). The runtime's Prisma code and dependencies are therefore behind a default
feature `prisma`; the engine always enables it (the owner ruled out leaving Prisma out of
the engine), and the native backend's `Cargo.toml` names the runtime with
`default-features = false` and turns `prisma` on only when the program has an `Op::Package`
call of a `prisma.*` function (`translate::runtime_features`). `hello-world` builds in 18 s
again, and its binary is about the same size either way (1,733,776 bytes without the
feature, 1,734,352 with it: the linker drops what is not reached). CI checks the runtime
without default features on stable and on 1.89.

Rejected:

- **Prisma's WebAssembly compiler inside the binary** (the app's own
  `query_compiler_fast_bg.wasm` under a pure-Rust WebAssembly interpreter, with the host
  imports its wasm-bindgen glue expects). It would compile for any 7.x the app installs,
  but the interpreter, adapter and parameterization ports stay specific to one client
  release anyway, it adds a WebAssembly engine and an interpretation cost per compile, and
  the native crate gives the same plans.
- **Hand-written SQL for Prisma's query language.** Prisma's query builders are thousands
  of lines of Rust; a reimplementation is exact only where tests happen to look, while the
  crate is exact by construction and the statement log checks the rest.
- **Node with the real client beside the binary** (a sidecar). The binary would need Node
  at run time and two processes would share one application; the interop spike measured
  Node as one file at 148 MB.
- **Embedding Prisma 6's engine** (`query-core`, `sql-query-connector` and quaint's native
  Postgres driver at `c2990dc`) for openclockwork. It would be a second, larger engine
  beside the compiler, for one app of the corpus on a superseded major, and its Postgres
  driver brings TLS (native-tls, OpenSSL on Linux) into the single binary. It stays a
  separate decision; until then Prisma 6 apps are refused by version.

What stays a diagnostic or a logged 500 is listed in
[diagnostics.md](diagnostics.md#nu0010-unsupported-package-api-or-version) and its
[known differences](diagnostics.md#known-differences): the `prisma-client` generator,
other client options and adapters, `$extends`, the array form of `$transaction`, a query
inside `Promise.all`, BigInt results, a Prisma error's text and Prisma 6 and older.

### Function values passed to package code (M14)

Until M14 an arrow function could only be the callback of a built-in that calls it at
once (`array.map(x => ...)`): it ran on the caller's frame. `$transaction(async (tx) =>
...)` is different: Prisma keeps the function and calls it later, after the caller has
suspended or even returned (`return this.prisma.$transaction(...)`), with a `tx` it made.
M14 makes such a function a value (IR 23 / LIR 17), for any package that takes a callback:

- **Frontend** (`handler.mjs` `functionValue`): an arrow function (async or not) written
  where a package takes a callback becomes IR `{ kind: 'function', params, body, async }`;
  a package reader gets it through its call context. It must be written there (not a
  function expression or a name), it may assign no variable of the enclosing function, and
  it may read only variables the method never assigns again (`NU0004` at the place
  otherwise).
- **IR and LIR**: the function lowers to a closure of the enclosing function, with `await`
  allowed inside when it is async, and `Op::Function { closure }` pushes it as a value.
  `lir::Closure` has an `async` flag; the verifier allows `await` only in an async
  closure's code and refuses to call an async closure in place.
- **Semantics: a copy of the frame.** The function value runs on a copy of the enclosing
  function's variables taken when it is made, plus its own parameters per call. Because of
  the frontend's two checks this is exactly what JavaScript's shared variables would show;
  objects are shared anyway (values are reference-counted).
- **Engine** (`vm.rs`): a `js::Function` whose call clones the snapshot frame and runs the
  closure (async: as a promise). **Native** (`codegen/body.rs`): the same, as a Rust
  closure that clones its captures and returns `js::async_fn(async move { ... })` for an
  async one.
- **Runtime**: `js::Function` (`typeof` is `"function"`; app code never holds one, so
  nothing else observes it), `NodeObject::Opaque` for package objects the app only passes
  around (Prisma's `tx`; reads and JSON refused), and an unref'd, clearable package timer
  (`js::timers`) for the transaction's timeout. A package calls the value with
  `value.as_function()?.call(args)` and settles its promise from the result; TypeORM's
  `dataSource.transaction(async (manager) => ...)` would map one to one.

Rejected:

1. **Shared environment cells** (closure conversion: captured variables boxed in cells
   that both the function and the method read and write). Full JavaScript semantics, but
   it changes every captured variable's access in the VM's frame layout and the native
   printer for every app, for one corpus site the copy rule refuses (canvhq's
   `wrappedVersions`). It stays the way forward if a package needs callbacks that write
   the method's variables.
2. **Running the callback on the caller's frame**, as built-in callbacks do. Impossible:
   the package calls it after the caller suspended or returned, past any borrow of its
   frame.
3. **A package-specific op** (`Op::Transaction { body }`, with `BEGIN`/`COMMIT` driven by
   the VM and the codegen). It puts Prisma into the core, which never names a package, and
   is no use for TypeORM's transactions or event callbacks.
4. **Lambda lifting** (the callback as a top-level LIR function, its captures passed as
   arguments). The same capture analysis plus a new kind of function in the wiring and the
   codegen; the frame copy gets the same result with the closure machinery that already
   existed (RxJS operator callbacks used a copy of the frame).

### Options of `NestFactory.create()`

`bootstrap.mjs` reads the options object property by property, and nothing is
dropped:

- `instrument` must be the `ObserveInstrument` of `createObserveModule()` (through
  the registry's `factories`); an instrument without `ObserveModule` imported is
  accepted, because real Nest then shows nothing either (measured);
- an option given with Nest 12's default value changes nothing and is accepted:
  `autoFlushLogs: true`, `preview: false`, `return503OnClosing: false` and
  `snapshot: false` (checked in `@nestjs/core`: e.g. `autoFlushLogs ?? true`); since M15
  `bodyParser` and `rawBody` take either value ([Express's layer](#expresss-layer-m15)),
  and since M20 `forceCloseConnections`: with `true`, the server aborts every open
  connection after the destroy and before-shutdown hooks and before it stops accepting
  (`server.rs`), as ExpressAdapter's `closeOpenConnections()` destroys the sockets before
  `server.close()`, the same in every 12.x release;
- `abortOnError` as a literal `true` or `false` (since M16 b1 each with Nest's
  `ExceptionsZone`: `true` logs, flushes and exits 1 without the `.catch()` handler,
  `false` rethrows to the application; see the ExceptionsZone bullet above), `bufferLogs`
  with either value, `logger` as an array of levels, `true` or `false`, and `cors` as
  `true`, `false` or the options of `app.enableCors()`
  ([The bootstrap](#the-bootstrap-maints));
- any other value of those, a logger object, `httpsOptions`, `cookies`, `forceConsole`,
  `moduleIdGeneratorAlgorithm`, `routeConflictPolicy`, `routeResolutionStrategy`,
  an option Nest does not have, and an HTTP adapter other than `new ExpressAdapter()` or
  `new FastifyAdapter()` are `NU0006` at the option, each saying why.

`logger` is the one a real app is most likely to pass. Until `log.rs` reproduced
`ConsoleLogger`'s levels, it was rejected, because log levels would have filtered lines
that were already different. A logger object still is, since M15 for another reason:
Nest writes the `InstanceLoader` lines through it in the order its injector settles each
module, which is not reproduced ([The application's own logger](#the-applications-own-logger-m15)).

### Why it looks like this

- **Facts, meaning and behavior stay apart, per package.** This is the split the rest of
  the project already has (frontend: facts of the program; translate: Nest's semantics;
  runtime: what is observable on the wire), applied to each package. The frontend is the
  only half that has source locations, so it validates options and reports them where
  they are written; the translator re-reads the JSON with `deny_unknown_fields`, so the
  IR contract between the two is checked, not trusted.
- **Rejected: special cases in the core.** `if (name === 'ServeStaticModule')` in
  `collect.mjs` and a matching branch in `codegen.rs` would have been shorter for one
  package. With twenty, every package would be spread over every core file, and nothing
  would say which packages are supported. A registry makes the list one array, and a
  new package a set of new files plus one line in each registry.
- **Rejected: translating the package's JavaScript like application code.** Following
  `forRoot()` into `node_modules` (as the frontend follows the application's own dynamic
  modules) reaches `fs`, streams, Express internals and `require()` at run time, far
  outside the translated subset, and it would differ with every package release anyway.
  The package's behavior is reimplemented instead, and difftested against the real one.
- **Rejected: embedding a JavaScript engine for packages.** It would keep Node's
  behavior by running Node's code, and lose the point of the project (no JavaScript at
  run time). The [JS-interop spike](design/js-interop-spike.md) measured it: QuickJS
  adds 1.9 MB but runs package code 4 to 19 times slower than Node, V8 serves 1.1 to 1.4
  times Node's requests per core (per call up to 2.7 times slower than plain Node) but
  adds 44 MB, and no engine brings Node's API, which 120 of the 410 npm
  packages the real-app corpus calls need; its recommendation is not to make interop the
  next milestone.
- **Rejected: serving static files from a route.** A route answers by method and path;
  `express.static` is `app.use()` middleware that runs after every route, answers
  `405` for other methods, falls through or passes errors on, and is followed by
  another layer (the fallback) and an error middleware. Modelling Express's layer
  stack once (`middleware.rs`) reproduces that order and error flow, and is what other
  packages that mount middleware (multer, sessions) need too.
- **Rejected: a plugin system loaded at run time.** The registries are static lists
  compiled into each half; packages ship with nest-ultrafast, so there is nothing to
  discover.

### Middleware order and errors

Nest's `init()` registers the routes (`registerRouter`), then calls `onModuleInit`
(`callInitHook`), then mounts its not-found and error handlers (`registerRouterHooks`).
`ExpressLoader.register` runs in `ServeStaticModule`'s `onModuleInit`, so for each options
object it mounts, between the two: `express.static` (on `serveRoot` if there is one),
`app.get('{*any}', renderFn)` (the `index.html` fallback, unless the URL matches
`exclude`), and an error middleware that turns `ENOENT` into
`NotFoundException('Cannot GET /x')`. Several `forRoot()` modules mount in the order their
hooks run (deepest module first, then container order), which `Plan::init_modules` gives.

The error flow follows Express and Nest exactly, because it is visible: `send` raises
`http-errors` (`createError(404, err)` for a missing file, `403` for `..`, `400` for a bad
escape, `412`, `416`); with `fallthrough` (the default) a 4xx before a file was found
calls `next()` instead; the missing-file middleware rethrows `HttpException`s and maps
anything whose `code` or `message` mentions `ENOENT`; Nest's error handler, mounted at
the root, maps an `http-errors` 4xx to `HttpException(message or status text, status)`
and answers through `BaseExceptionFilter`. That reply keeps the headers `send` had set:
a `416` carries the file's `ETag`, `Last-Modified` and `Content-Range`, and a non-JSON
`Content-Type` is replaced (Nest logs a warning). The `sendFile` callback of the
fallback answers its own errors with `res.status(404).send(...)`, which keeps `send`'s
`text/html` `Content-Type` on a JSON body. Each of these is a difftest case.

A path option is computed when the application starts, as in Node: `join(__dirname,
'..', 'client')` and `dirname(fileURLToPath(import.meta.url))` are relative to the
compiled module, which the binary stands in for (`FsPath::App`, resolved from
`<app>/dist/app`); `process.cwd()` and relative strings are relative to the working
directory (`FsPath::Cwd`).

### Version policy

**A tested range, up to the next major (owner decision, 2026-12-14).** Nest core, every
supported package and the npm packages they run whose behavior the runtime reproduces by
hand are checked against what is installed, read from its `package.json` where Node
would load it. Each accepts the version that was measured and difftested, and every
later release before the next major; for a 0.x package, before the next minor, since
semver lets a 0.x minor break. A version below the tested one was never compared, and
the next major is where breaking changes are announced: both fail the build with
`NU0010` where the application uses what they provide, rather than produce a binary that
may answer differently. A prerelease (`13.0.0-beta.1`, `12.7.0-rc.1`) is never inside a
range; build metadata (`+sha.1`) is ignored, as semver orders versions.

What makes a range safe rather than hopeful is the daily drift workflow
([`.github/workflows/drift.yml`](../.github/workflows/drift.yml), which runs
[`scripts/ci/drift.mjs`](../scripts/ci/drift.mjs); [difftest.md](difftest.md#ci)): it
reads the ranges from the registries below, installs the newest in-range version of
everything with no lockfile (each single range becomes an npm override; a list of exact
releases does not: since M17b the root's own `cron` follows the release the newest in-range
`@nestjs/schedule` pins, `paired()`, as npm pairs them for an application, and luxon's row
is read from the copy cron loads, `LOADED_BY`), and runs `nest-ultrafast check` on every difftest app and
the difftest in both modes, plus `cargo test -p nest-ultrafast-runtime --test
serve_static --test config --test jwt --test file_type --test file_type_inflate --test
cron`, the tests that compare the runtime's ports of npm code (send's helpers, mime-types'
table, dotenv's parser, es-toolkit's `toPath`, since M11 jsonwebtoken and ms, since M16b
file-type and its inflater, since M17 cron and luxon) with the installed packages. A release that changes an answer turns that workflow red the day it
is published; the fix is support for the new behavior or a ceiling below that release.
`node scripts/ci/drift.mjs --pin name@version` measures one version the same way in a
scratch copy, which is how a floor is raised. The earlier policy pinned
exact versions; it failed every fresh install within days of an upstream patch (Observe
had 35 releases in 90 days, and `nest new` writes `^0.3.0`) while protecting against
nothing the drift workflow does not see.

One spec syntax serves both registries: `>=a.b.c <x.y.z` (releases, floor included,
ceiling excluded) or an exact version. `frontend/lib/versions.mjs` (`versionMatches`)
and the translator's `packages::version_matches` read it alike;
`crates/nest-ultrafast-translate/tests/versions.rs` asserts one table of edge cases
(the floor, the ceiling, prereleases, build metadata, malformed specs) on both, and that
every registry entry is the policy's range or one of the exact pins documented below.

**Nest core.** `frontend/lib/bootstrap.mjs` checks it where the application calls
`NestFactory.create()` (the located `NU0010`), with `NEST_CORE` of
`frontend/lib/versions.mjs`, the same mechanism as a package's `versions` and
`runtime`: Nest is core, so the check lives in core, not in the package registry.

| Checked | Resolved from | Range |
| --- | --- | --- |
| `@nestjs/core` | the file that declares `NestFactory` | `>=12.0.0 <13.0.0` (since M18; `>=12.5.0` from M16) |
| `@nestjs/common`, `@nestjs/platform-express` | `@nestjs/core` (Nest loads the adapter from there) | `>=12.0.0 <13.0.0` |
| `express` | `@nestjs/platform-express` | `>=5.2.1 <6.0.0` (the adapter pins 5.2.1 below 12.2.0, 5.3.0 from it) |
| `rxjs` (observables in handlers and interceptors run on the runtime's port, `js/rx.rs`) | `@nestjs/core` | `>=7.8.2 <8.0.0` |
| `class-validator`, `class-transformer` (at `new ValidationPipe()`) | `@nestjs/common` (its `loadPackage`) | `>=0.15.1 <0.16.0`, `>=0.5.1 <0.6.0` |
| `class-transformer` (at `ClassSerializerInterceptor`) | `@nestjs/common` | `>=0.5.1 <0.6.0` |
| `file-type` (at `FileTypeValidator` without `skipMagicNumbersValidation`, M16b) | `@nestjs/common` | `22.3.0`, exact (below) |
| `strtok3`, `token-types`, `@tokenizer/inflate`, `uint8array-extras` (with it) | `file-type` | `>=10.8.0 <11.0.0`, `>=6.2.0 <7.0.0`, `>=0.6.1 <0.7.0`, `>=1.6.0 <2.0.0` |
| `@borewit/text-codec` (with it) | `token-types` | `>=0.2.3 <0.3.0` |

**The exception: file-type, exactly 22.3.0 (M16b).** Where `FileTypeValidator` reads the
file's bytes, the file-type that `@nestjs/common` loads is checked at the validator and
must be 22.3.0, the way mime-db is pinned and for the same reason: file-type is a table of
signatures that grows, and each minor changes what is detected (22.1.0 to 22.2.0 added
`caf` and `dff`, 409 changed lines; 22.2.0 to 22.3.0 changed 271 lines of its source). Under
a range, a newer file-type would make the binary answer "not detected", or an older type,
for a file Node now names, and only for formats no difftest case uploads, so the drift
workflow could stay green while the answers differ. The pin costs nothing today: every
`@nestjs/common` whose `FileTypeValidator` is accepted, 12.5.0 to 12.7.2, declares `"file-type": "22.3.0"` exactly as a
regular dependency, so every install of a supported Nest has it (below 12.5.0, since M18,
`ParseFilePipe` and its validators are refused: [diagnostics.md](diagnostics.md#releases-before-a-fix)). When a later
`@nestjs/common` moves it, the build fails with `NU0010` at the validator and the drift
workflow turns red that day; the fix is porting the new release's differences and moving
the pin. What file-type runs follows the normal rule, since the port reproduces mechanical
reads there, not a table: the ranges in the table above. The oracle test gave 0
differences with the lockfile's strtok3 10.8.0 and token-types 6.2.0, and with npm's
newest, 10.10.1 and 6.2.1, too (that run predates the ZIP reader, whose answers the drift
workflow's run of the same test covers); @tokenizer/inflate 0.6.1, @borewit/text-codec
0.2.3 and uint8array-extras 1.6.0 were npm's newest. With `skipMagicNumbersValidation:
true` Nest never loads file-type, and nothing is checked. Rejected: `>=22.3.0 <23.0.0` with
the drift workflow as the guard (a new signature changes answers only for its own format);
reading the installed file-type into the binary at build time (it is code, not data, so
each release needs a port anyway). [How the detector is ported](#file-type-m16b).

**The floors of M16: 12.5.0, and `@nestjs/swagger` 12.1.2.** They are the releases
e-invoice-eu installs. Lowering a floor below a release that changed behaviour means the
binary must answer as each installed release does, so a floor came with a rule: the
packages' `dist` was diffed between the new floor and the old one (12.5.0 to 12.6.2,
swagger 12.1.2 to 12.1.3), every behavioural change was probed against real Nest 12.5.0,
12.6.0 and 12.6.3, and each reachable one is either reproduced per installed release (one
flag, when that is cheap and exact: multer's limits, the Swagger guard) or listed in
`FIXED_IN` of `frontend/lib/versions.mjs`: the runtime does what the fixing release does,
and under an older installed release (`installedBefore(dir, fix)`) the form that answers
differently is a located diagnostic whose message names both versions (a global prefix
`exclude` entry ending with `/` before core 12.6.1, `getSchemaPath()`/`refs()` arguments
that throw before swagger 12.1.3; the table is in
[diagnostics.md](diagnostics.md#releases-before-a-fix)). The `floor` job of
`.github/workflows/drift.yml` runs the whole difftest in both modes at the floor
releases every day; `scripts/ci/drift.mjs` leaves out (and names) an app the check refuses
only for such a release, so the job stays green with `bootstrap` refused and fails on any
other difference (M16's measurement at 12.5.0:
[history/measurements.md](history/measurements.md#nest-core-floor-1250-m16)). Rejected:
modelling every difference (most are microtask scheduling inside Nest or features the
subset refuses, and a model of an old release's bug would need its own difftest), and a
floor without a rule (the drift at the floor would be red, or silently different where the
difftest has no case).

**Nest core from 12.0.0 (M18).** The owner's wish (2026-12-18) was the whole 12.x major
below the tested release, under M16's rule rather than by widening the spec. The `dist` of
the three packages was diffed release by release from 12.0.0 to 12.5.0 (the 17 releases before 12.5.0;
common and core change in 13 steps each, the adapter in 9), and every change a form
of the subset can reach was probed against real Nest on both sides of its fix. Thirteen
groups of differences (R1 to R13, plus three that the probes found: core's `errorCode` for
a string response, and the adapter's Content-Type check at 12.1.2 and 12.2.0) are
**reproduced** per installed release, because none can be refused at build time: each
depends on the request, the environment or a failed start, and refusing their forms
(`setGlobalPrefix()`, `ParseUUIDPipe`, `Logger`, `ValidationPipe`) would refuse nearly every
application on 12.0 to 12.4, which defeats the floor. The forms that cannot be reproduced
exactly are **refused** naming both releases: file uploads below 12.5.0 (decision D1:
multer 2.2 to 2.4 and four file-type releases would be ports of their own, and engine size),
`ParseUUIDPipe` `version` 1, 2, 6, 8 and `'all'` below common 12.1.2, and `Logger`s the
runtime cannot tell apart once the application sets levels below common 12.1.1. Every row,
with what differs and how it is proven, is in
[diagnostics.md](diagnostics.md#releases-before-a-fix).

*The `releases` record.* The frontend computes one record of named booleans,
`releasesOf(coreDir)` in `frontend/lib/versions.mjs`, where `bootstrap.mjs` resolves
`@nestjs/core`: each switch of `MODELLED_IN` (`prefixNotFound`, `excludedNotFound`,
`builtinErrorCode`, `uuidV3Variant`, `uuidAll`, `consoleLogger1211`, `loggerArgs`,
`stripFalsyConstructor`, `express53`, `propertyHierarchy`, `flushOnInitFailure`,
`listenFlush`, `filterErrorCode`, `jsonContentType`, `objectBodyWarning`, and M20's
`sseMessageCopy` and `sseErrorEvent`) is `true` when
every package it names is installed at its fixing release or later, `@nestjs/common` and
`@nestjs/platform-express` resolved from `@nestjs/core` and express from the adapter, as
Nest loads them. It travels as IR `program.bootstrap.releases` (IR 31) and LIR
`Bootstrap.releases` (LIR 26; left out of the JSON when every switch is `true`, so an
application on the newest releases lowers to the same program as before), and the runtime holds
it in `crates/nest-ultrafast-runtime/src/releases.rs`: the engine sets it first thing at
startup, native `main()` does the same from generated code, and runtime code reads a
field (`releases::get().uuid_all`); a missing field defaults to `true`. Why this shape:
`versions.mjs` stays the one place that knows releases (`FIXED_IN` for refusals,
`MODELLED_IN` for switches, both read by `scripts/ci/drift.mjs` too); each switch is about
named packages, so a mixed install (common 12.0 with core 12.5, which npm overrides can
produce) is described exactly (`excludedNotFound` needs core and the adapter, `express53`
reads express itself); and a later floor change adds a field with a default, not an IR
format. Rejected: **a version number in the IR** that the runtime compares (the runtime
would have to know which release fixed what, a second copy of that knowledge in Rust,
and a mixed install has no single version); **loose bootstrap fields** like M16's
`serveFiles` (fifteen IR fields and an IR change for every later switch); **refusing the
old releases' forms** (above). One switch needed more than the record: R1 depends on the
prefix as written (`'api'` against `'/api'`), which the lowering normalizes, so LIR
`GlobalPrefix.written` keeps it when it differs.

*The floor job* pins `@nestjs/core` 12.0.1, `@nestjs/common` 12.0.0 and
`@nestjs/platform-express` 12.0.1: core and the adapter at 12.0.0 declare `@nestjs/*` ^11
peers and install only with `--legacy-peer-deps`, which would change how npm resolves every
other peer in the job (decision D2), and 12.0.1's JavaScript is 12.0.0's. It pins
`express` 5.2.1 too, since `drift.mjs` turns each single range into an npm override and would
otherwise put express 5.3.0 under the adapter 12.0.1. Two applications are left out by
name below a release (`LEFT_OUT`): `params-uuid`, whose `ParseUUIDPipe` options the older
types lack, and `caught-errors`, one of whose requests is refused at run time
([diagnostics.md](diagnostics.md#releases-before-a-fix) has the run).
The frontend never resolves `<package>/package.json` through `require.resolve`: Nest's
packages add `./package.json` to their `exports` only at 12.2.0, so below it that resolve
fails; `versions.mjs` `resolvePackageDir`/`loadedPackageDir` walk `node_modules` instead.

**M17's floors: `@nestjs/schedule` 12.0.0 and `@nestjs/throttler` 6.6.0** (owner
decision: the whole 12.x of schedule, and throttler from its first release that accepts Nest
12), under the same rule: the `dist` of every release in between was diffed, and each
reachable difference is reproduced per installed release (the throttler's tracker and block
order, `MODELLED_IN`) or refused below its fix (`initialDelay` before schedule 12.0.2,
`waitForCompletion` and a job named `__proto__` before 12.0.3, a scheduled class behind a
`useExisting` alias before 12.0.4, throttler values that are not positive numbers before
6.7.1; `FIXED_IN`). The `floor` job pins them too. Measured by swapping the packed releases
into a checkout's `node_modules` (not a full `drift.mjs --pin` run): at schedule 12.0.0,
`schedule` (17/17) and `sample-27-scheduling` (`schedule.mjs` 1/1) match in both modes and
`schedule-jobs`/`schedule-shutdown` are refused for `waitForCompletion`; the three throttler
apps match 46/46, 19/19 and 16/16 at 6.6.0, 6.7.0 and 6.7.1 in both modes (M17 b2, b3,
Node.js 26.15.0).

Before M16 the floor was 12.6.2 (the whole difftest matched 656/656 against it once:
[history/measurements.md](history/measurements.md#nest-core-floor-before-m16)).

Express's own dependencies (qs, body-parser, router, path-to-regexp, fresh, etag,
statuses, cookie, finalhandler, type-is, ...) are not checked one by one, although the
core reproduces parts of them (`querystring.rs`, `body.rs`, `router.rs`,
`path_pattern.rs`): Express declares them with caret ranges, so a fresh install takes
whatever is newest in them, and listing Express's whole tree would turn the check into
a lockfile that fails at every patch. That boundary is exactly what the drift workflow
watches: the params, pipeline and bootstrap difftest apps exercise those ports against
the newest versions npm installs under Express 5.

**Packages.** A package module's `versions` holds its range; `runtime` lists what it
runs, each resolved as Node loads it from the entry before, or from the package a third
element names (`['es-toolkit', '>=1.53.1 <2.0.0', '@nestjs/config']`: @nestjs/config
loads it itself, not through dotenv). Per dependency, the choice and why:

| Package (range) | Runs | Spec | Why |
| --- | --- | --- | --- |
| `@nestjs/serve-static` `>=12.1.1 <13.0.0` | `express` | `>=5.2.1 <6.0.0` | as the core |
| | `serve-static`, `send` | `>=2.2.1 <3.0.0`, `>=1.2.1 <2.0.0` | range: a byte-for-byte hand port (headers, ranges, redirects, ETag); acceptable because the drift workflow runs the serve-static difftest app (60 cases) and `tests/serve_static.rs` against the newest |
| | `mime-types`, `mime-db` | `3.0.2`, `1.54.0`, exact | the runtime's Content-Type table is generated from them (`mime_table.rs`), and a newer mime-db changes types of extensions the difftest never requests: exact, so a new mime-db fails the build (and the drift workflow, the day it is published) instead of answering an old type. Reading the installed table into the binary at build time would make any version exact by construction, but it carries the table through the IR, the LIR (a version bump), both backends and the runtime for a database released about once a year; the update today is `node crates/nest-ultrafast-runtime/src/packages/serve_static/mime_table.mjs` and a new pin |
| `@nestjs/cache-manager` `>=12.0.5 <13.0.0` | `cache-manager`, `keyv` | `>=7.2.9 <8.0.0`, `>=5.6.0 <6.0.0` | range: expiry and by-reference values are hand-written; the cache-manager difftest app (60 cases) checks them against the newest |
| `@nestjs/event-emitter` `>=12.0.3 <13.0.0` | `eventemitter2` | `>=6.4.9 <7.0.0` | range: unchanged since 2022, and the package itself pins 6.4.9 |
| `@nestjs/config` `>=12.1.1 <13.0.0` | `dotenv`, `es-toolkit` | `>=18.0.3 <19.0.0`, `>=1.53.1 <2.0.0` | range: dotenv's parser is ported as a matcher of its regular expression and es-toolkit's `toPath` by hand, both compared with the installed packages by `tests/config.rs`. 12.1.1 pins them exactly; a later @nestjs/config may bring dotenv 18.0.10 and es-toolkit 1.54.0 (newest in range on 2026-12-14): dotenv 18.0.3 and 18.0.10 parsed 200,000 generated inputs alike, and es-toolkit's `compat/util/toPath.js` is byte-identical in 1.53.1 and 1.54.0. That is evidence, not proof; the drift workflow is the guard |
| `@nestjs/typeorm` `>=12.0.3 <13.0.0` (M13) | `typeorm` | `>=0.3.31 <0.4.0` or `>=1.1.3 <2.0.0` | two ranges: the corpus installs both majors; every slice compared 0.3.31's Node oracle with 1.1.3's, and the binary follows the installed major where they differ ([above](#nestjstypeorm-and-postgres-m13)) |
| | `pg` (loaded by typeorm) | `>=8.21.0 <9.0.0` | range: the client is a port of node-pg 8.23.1; 8.21.0 (scrape-dojo's) matched its Node oracle on two apps |
| `@prisma/client` `7.10.1` exact (M14) | `prisma`, the generated client, `@prisma/adapter-pg` | `7.10.1` exact (client: `clientVersion` 7.10.1, `engineVersion` `d1b3f37`) | exact: the binary links the query compiler of one engine hash and ports the TypeScript of one client release (serialization, parameterization, interpreter, adapter, data mapper), and each Prisma release ships its own engine hash, whose plans may differ ([above](#prisma-7-m14)) |
| | `pg` (loaded by the adapter) | `>=8.21.0 <9.0.0` | as for TypeORM: the same node-pg client |
| `@nestjs/observe` `>=0.3.30 <0.4.0` | nothing it sends | | reproduced unconnected; `difftest/observe.mjs` compares the notice texts and trace-id rules, and `nest-new.yml` scaffolds with the newest `@nestjs/cli` 12.x daily |
| `@nestjs/schedule` `>=12.0.0 <13.0.0` (M17) | `cron` | `4.4.0`, exact; since M17b `4.4.0`, `4.4.1` or `4.4.2` | every 12.x release declares `"cron": "4.4.0"` exactly; the runtime ports cron's parser, its error texts and its next-instant search, which a cron release may change for inputs no difftest has. M17b accepts the two later patch releases, which differ only in DST fix-ups, as two switches per job (an override can put them under @nestjs/schedule). A later @nestjs/schedule that moves its pin outside the three fails the build at `ScheduleModule.forRoot()` and the drift workflow that day |
| | `luxon` (loaded by cron) | `>=3.7.0 <4.0.0` | range: cron 4.4.0 takes `~3.7.0`, and 3.7.0 to 3.7.2 differ only in luxon's `VERSION` string; `tests/cron.rs` compares the port with the installed luxon (the drift workflow runs it against the newest) |
| | the tz database (not npm) | jiff-tzdb `=0.1.9` (2026e) | the release of the oracle Node's ICU (`process.versions.tz`, asserted by `tests/cron.rs`): a newer one changes offsets Node does not have yet. A Node release with new tz data means moving the pin |
| `cron` `4.4.0`, `4.4.1` or `4.4.2`, exact (M17b; the application's own import) | `luxon` (loaded by cron) | `>=3.7.0 <4.0.0` | the same three releases and switches as under @nestjs/schedule; another 4.x is refused with the version message naming them (decision D2). Only cron's `DateTime`s are reproduced; luxon's own functions are refused |
| `@nestjs/throttler` `>=6.6.0 <7.0.0` (M17) | nothing | | 6.6.0 is the first release whose peers accept Nest 12; the guard, the storage and `normalizeIp` are reproduced per installed release (`FIXED_IN`, `MODELLED_IN`) |

The translator checks a package module call's `package.version` from the IR against the
same specs (`Package::versions`); Nest core's version is not in the IR, so its check is
the frontend's alone.

### Adding a package

1. `frontend/lib/packages/<name>.mjs`: export `{ specifier, versions, runtime, help,
   modules: { Export: { method(context, call) } } }`, with `versions` the difftested
   version up to the next major and a spec for each package in `runtime`
   ([Version policy](#version-policy)). Read each option with
   `values.mjs` (`literal`, `objectEntries`, `fsPath`) and `context.report(node,
   message)` every option you do not support, naming it. Add it to `PACKAGES`.
2. `crates/nest-ultrafast-translate/src/packages/<name>.rs`: implement `Package`
   (`specifier`, `versions`, `check`, `layers` and the native side `rust_factory`,
   `rust_layers`), parse the options into a typed struct with `deny_unknown_fields`,
   write them as a shape of `nest_ultrafast_lir::packages`, and add it to `PACKAGES`.
   The engine's package module (`crates/nest-ultrafast-engine/src/packages/`) reads the
   same shape.
3. `crates/nest-ultrafast-runtime/src/packages/<name>/`: the behavior, against the core's
   extension points; compare its helpers with Node in a `tests/` file where they are
   ports of npm code.
4. A difftest app that uses every supported option, the corpus app's cases, and the
   package's row in [diagnostics.md](diagnostics.md#nu0010-unsupported-package-api-or-version).

A package with services, enhancers or decorators fills the other fields and trait
methods ([What a package can contribute](#what-a-package-can-contribute)); cache-manager
and event-emitter are the examples.

### Socket.IO in the runtime (M24)

`runtime/src/socketio/` is a hand port of engine.io 6.6.13, engine.io-parser 5.2.3,
socket.io 4.8.4, socket.io-parser 4.2.7 and 4.2.8, socket.io-adapter's in-memory adapter
and the way `IoAdapter` uses them. Its module documentation has the parts and the edge
towards application code; this is what stands behind them.

- **Where it sits.** `ws::Setup` takes `Endpoint::SocketIo`. The server asks it about a
  request before the adapter (Express) sees it, as socket.io's `request` listener does, and
  hands it upgrades. An application without one pays a check of an `Option` per request.
  WebSocket frames, limits and closing are `ws/`'s; it gained one thing, the callback of
  `send()` (`Client::transmit`), since engine.io writes the next packets only when the last
  are written.
- **Turns and ticks.** socket.io leans on `process.nextTick()`: a decoded packet reaches its
  socket in one, its event the listeners in another, and a transport is writable again in a
  third. The microtask loop (`js/promise.rs`) has Node's queue for it: ticks run when the
  code that runs is done, in front of the microtasks it queued. So a packet of several
  events calls every handler before the first handler's promise goes on, and of two
  `volatile` packets in one turn the second is dropped.
- **Requests in the same packet as an upgrade.** Without `cors`, engine.io opens the session
  behind an `await`, and what came in one TCP packet with the request is read before that and
  lost; with `cors` its middleware is asynchronous first, and nothing is lost. Both are
  reproduced.
- **Timers.** A client has a ping timer and at times two more, which hardly ever fire. They
  are in one ordered map with one task that sleeps until the first (`socketio/timers.rs`);
  `js/timers.rs`, which looks at all its timers, is for the application's few. 5,000 idle
  WebSocket clients cost 25 KB each and 1.2 % of a core at the default heartbeat (Node:
  19 KB, 1.3 %).
- **The feature `socketio`** (default) has the module and the browser's client, 0.3 MB of raw
  deflate streams that also serve as gzip bodies; it makes a stripped binary 0.68 MB larger
  (arm64 macOS). Without it nothing of this is compiled. The
  engine always has it; a `--native` build gets it through `runtime_features`, only for an
  application with gateways on `IoAdapter`.
- **Known differences.** Compressed bodies hold the same bytes, compressed by other code
  (`miniz_oxide`; brotli, which only a client that prefers it to gzip gets, is stored
  uncompressed). `handshake.time` has a text only in UTC, like `Date`'s `toString()`. The
  runtime treats a target with a `#` or in absolute form as [everywhere](diagnostics.md).
- **Proof.** `tests/socketio.rs` runs raw clients, generated packets and requests and the
  real `socket.io-client` against the port and against the installed `IoAdapter`.
  `NEST_ULTRAFAST_IO_DIR` names other `node_modules` (socket.io-parser 4.2.7).

## Engine mode

`nest-ultrafast build --app <dir>`, the default build since M7, makes `<dir>/dist/app`
without generating Rust or running cargo:

1. **frontend**, as above: the IR, or diagnostics.
2. **lower** (`crates/nest-ultrafast-translate/src/lower.rs`): the IR, with Nest's
   semantics applied, as a [`lir::Program`](../crates/nest-ultrafast-lir/src/lib.rs),
   the same program the native backend prints. What it cannot express is a located
   `NU0011` in both modes ([diagnostics.md](diagnostics.md#nu0011-no-lowering-yet)).
3. **attach** (`crates/nest-ultrafast-cli/src/engine.rs`): copy the prebuilt engine,
   append the encoded program with a trailer, and on macOS sign the result again.

The engine (`crates/nest-ultrafast-engine`) is the runtime plus a bytecode VM, built
once per platform with no application inside. At startup it reads its own file, finds
the program at the end, checks it, assembles the runtime's container and routes from it
and serves. The owner decided on 2026-12-13 that this becomes the default build: users
need no Rust toolchain, a build takes as long as the frontend, and building for another
platform is picking another engine. M6 added it as an opt-in (`--engine`) and made every
difftest app match in it; M7 made it the default. The cargo path stays as the native
backend, `--native`, and `--engine` is still accepted, as a deprecated alias of the
default (it cannot be combined with `--native` or `--debug`). Since M8 the prebuilt
engines come with the npm packages, next to the CLI ([Distribution](#distribution)); in
a checkout the engine is built there ([The engine binary](#the-engine-binary)).

**When `--native` is the better choice.** The native build links only what the app's
code reaches and runs handler code that rustc compiled instead of interpreting it. On
the [benchmark](benchmarks.md)'s database apps
([2026-12-17-374c06a-db](../bench/results/2026-12-17-374c06a-db.md), Apple M5) its
binaries were 3.07 to 9.58 MiB against the engine's 12.30 to 12.38, idled at 5 to 14 MiB
against 23 to 28, were ready in 14 to 17 ms against 18 to 19, and served 0.87 to 1.53
times Node's requests per second against the engine's 0.85 to 1.54: there the database
bounds both. It needs a Rust toolchain and a cargo build per app (15 to 51 s cold, 1.4 to
2.1 s as a rebuild, against 0.64 to 0.75 s for an engine build). The earlier run without
a database, where the interpreter's cost showed in requests per second, is in
[history/measurements.md](history/measurements.md#the-2026-12-13-benchmark-without-a-database).

### One lowering, two backends

```text
 the app's TypeScript
   │  frontend (Node): the program's facts, or located diagnostics
   ▼
 IR (versioned JSON)
   │  translate: check the wiring with the runtime's container (NU0009, NU0005),
   │             then lower it once, with Nest's semantics (lower.rs; NU0011)
   ▼
 LIR (lir::Program)
   ├──▶ lir::encode ──▶ appended to the prebuilt engine ──▶ dist/app  engine (default)
   └──▶ codegen.rs: main.rs ──▶ cargo ──▶ dist/app                 --native
```

Everything that decides *what* the application does happens once, in `lower.rs`, and
is written down in the LIR: which routes exist and in which order Express sees them
(`nest::mapped_routes`), paths with the global prefix, status codes, `@Header()` order,
the dependency injection graph (the same `di::Graph` the build checks), which calls go
to a statically known class and which go by name (`wiring::Shape`), which methods are
lifecycle hooks and which can be called by name, how each handler parameter is read
and piped, which guards, interceptors and pipes run in which order, and for every body
which runtime operation runs in which order (including what is never evaluated: the
status argument of `HttpException`, the arguments `String()` ignores). A backend only
carries that out: the engine interprets the program, and the native backend
(`codegen.rs`) prints it as Rust and has cargo compile it. Neither backend reads the
IR. A difference between the two backends is then a bug in one backend's *execution*,
never two readings of Nest.

Since the native backend reads LIR, what the lowering cannot express fails both builds
with the same `NU0011`, and the wiring is checked once before lowering, so the
fourteen Nest-worded startup errors of `difftest/wiring.mjs` are the same in both modes.

The engine reuses the runtime for every semantic rule. A VM instruction is one call of
the same function the native backend's generated code calls: `Binary{add}` is
`js::add`, `Get{key}` is `js::get`, `ThrowBuiltin` is `Thrown::builtin`, `Iterate{find}`
is `js::find`, a class is created by the runtime's `Container` through a
`di::Factory`, a route is a `pipeline::Handler` run by `pipeline::run`. The runtime
gained no engine-specific code; it only had to accept closures where it took function
pointers (factories, hooks, dispatch, parameter readers), because the engine builds
them at startup from data.

### LIR

`crates/nest-ultrafast-lir` holds the types both sides depend on (translate writes
them, the engine reads them), and nothing else: no runtime, no Nest semantics.

- **`Program`**: `bootstrap` (port, host, global prefix, shutdown signals, CORS, the
  `logger` option and `bufferLogs`, the statements before and after `listen()`, the
  `app.get()` providers, the `.catch()` handler's status and lines, the middleware
  package modules mount), `graph` (modules, classes,
  providers, exports, symbols: the container's input as data), `classes` (each class's
  fields in constructor order, its hooks, its methods by name), `functions` (every
  method, handler, `useFactory`, `useValue`, field initializer, metadata value, module
  argument, entity constructor, getter and `@Transform()`), `globals`, `values`,
  `factories` (indices into `functions`), `dtos`, `entities`, `instances` (the `new X()`
  enhancers), `packages` and `package_classes`, and `routes` (method, path, status,
  headers, controller instance, handler, metadata, guards, interceptors, parameters with
  their readers and pipes).
- **`Function`**: parameter and slot counts, what each parameter is (a value, an
  `ExecutionContext`, a `CallHandler`), `async`, the class or entity of `this`, its code,
  and the closures of its arrow functions.
- **`Op`**: the instructions (below).

**Versioning.** `LIR_VERSION` (now 32; what each version added:
[history/milestones.md](history/milestones.md#lir-versions)) changes with every change an older engine could not read or would read differently. It is checked three times: the build reads the
version from the engine binary's marker (`nest-ultrafast-engine:lir=` and four bytes,
kept by `#[used]`) and refuses an engine of another version before writing anything;
the payload trailer carries the version, so the engine refuses another one before
parsing; and `decode()` reads the JSON's `lirVersion` before the rest, so a newer
program is reported as "built for LIR version 11" rather than as an unknown field.
Then `verify()` checks every index (functions, slots, fields, dependencies, closures,
classes, modules, tokens) and that `await` appears only in async functions, so the VM
can index without checks and a corrupt payload fails at startup, not in a request.

**Serialization: JSON** (serde, `deny_unknown_fields`). The program of `params` is 30 KB,
`async` 41 KB, and decoding it is well under a millisecond next to a process start.
JSON costs no new dependency (the workspace already uses serde), is exact enough
(numbers are strings: JSON has no `NaN`/`Infinity`, and Rust's shortest round-trip text
reads back the same `f64`), and is readable: `build --emit` prints it, which
is how one inspects what the engine will run. Rejected: **bincode/postcard** (a new
dependency and a format that cannot be read without the exact Rust types; the version
check already gives the compatibility guarantee a binary format would be chosen for);
a **hand-written binary encoding** (a second codec to keep in step with the types, for
a few KB). If payload size or decode time ever matters, the codec is one function on
each side.

### The bytecode and the VM

The VM (`crates/nest-ultrafast-engine/src/vm.rs`) is a **stack machine**. An expression
is lowered in post-order (operands, then the operation), so lowering is one recursive
walk over the IR with no register allocation, and an instruction's operands are
implicit. A register machine (Lua, V8's Ignition) dispatches fewer instructions, but
here an instruction's cost is the runtime call and the `Value` clones it does, not the
dispatch; the switch would be worth it only if a profile said so, and it would change
only the lowering and the loop.

**Control flow is structured**, as in WebAssembly: `If { then, otherwise }` and the
short-circuit operators `And/Or/Nullish { right }` carry their blocks instead of jump
offsets. The IR's subset has no loops, so this loses nothing. It keeps verification to
index checks (no jump targets to validate), lets the native backend print every block
back as an `if` (stack code with arbitrary jumps would have to be decompiled), and keeps
the interpreter a loop over the current block with a stack of where to continue when a
nested block ends.

**Frames and slots.** A call has a vector of slots (parameters first, then every
`const`, `let`, closure parameter and temporary the lowering allocated; `undefined` at
the start) and what the call was given besides its arguments (`vm::Call`): `this` (an
engine `Instance`: the injected dependencies by index and the fields as `di::Field`s),
the object that is `this` in an entity's code, and a guard's or interceptor's
`ExecutionContext` and `CallHandler`. Calls pad missing arguments with `undefined` and
drop extra ones, which are still evaluated, as the native backend does.

**Closures** (arrow functions) run on the slots of the function that contains them: a
JavaScript closure sees the enclosing *variables*, not copies, and in the supported
subset an arrow never outlives the call that runs it (it is an array method's callback
or a local `const` that is only called). So a closure needs no environment object;
`Iterate` and `CallClosure` set its parameter slots and run its block on the same frame.
The one closure that outlives its call is an RxJS operator's callback (`map`, `tap`
inside an interceptor): `RxPipe` gives it a copy of the frame taken when the operator is
made, and each call runs on a fresh copy of that. That is the JavaScript meaning here
because the frontend lets such a callback read only locals that are never assigned
again (the native backend copies the same locals into its Rust `move` closure, see
below).

**`async`.** An async function's body is a Rust `async` block that runs the interpreter;
at `Await` it does `js::await_value(value).await`. `js::async_fn` runs it up to the
first `await` and returns its promise, and the runtime's microtask queue resumes it, in
exactly the order the native backend's `async` blocks get ([Promises and
await](#promises-and-await)). A plain function and a closure run the same interpreter,
polled once with a no-op waker: they contain no `Await` (verified), so they finish in
that poll. Everything runs under the realm lock that `pipeline::run` and
`Container::start` take, as native code does.

The program is leaked at startup (it lives as long as the process), so its strings are
the `&'static str` the runtime takes for names, keys, paths and the port's variable.

### The native backend: Rust from LIR

`codegen.rs` reads a `lir::Program` and nothing else. The generated code still calls the
runtime directly (no VM in a native binary), so the native backend keeps what it is
for: handler code compiled by rustc, linked with only the runtime the app reaches.

**Stack code back to expressions.** `codegen/body.rs` walks a function's stack code with
a stack of Rust *expressions* instead of values. An instruction that computes a value
pushes the expression that computes it (`Load{3}` pushes `s3.clone()`, `Get{"id"}` pops
`x` and pushes `js::get(&x, "id")?`); an instruction that consumes values nests their
expressions in its own. Rust evaluates arguments left to right, which is the order the
stack code pushed them, so the nesting keeps the evaluation order, and a typical
statement prints as one line, like the old IR printer's. Only an instruction with an
effect of its own becomes a statement (`Store`, `SetField`, `Set`, `Pop`, `Return`, a
throw, an `if` that leaves no value, `Update`, `MethodOf`). Before it, every expression
still waiting on the stack is computed into a `let` ("flushed"): those values were
pushed before the effect, so they must be computed before it. That is what keeps
`a + (a = 5)` adding the old `a` without the printer knowing anything about
assignments. `Dup` flushes too, so no expression is ever printed twice.

**Blocks.** `If` becomes a Rust `if`: a statement when its blocks leave no value, an
expression when each leaves one (`cond ? a : b`); `And`/`Or`/`Nullish` become
`{ let l = left; if l.truthy() { right } else { l } }`, or, when the right side has
statements (an assignment), a `let mut` that the right side overwrites. Structured
control flow is what makes this a printer: there are no jumps to reconstruct.

**Slots.** A slot is a Rust variable `s<n>`, declared `Value::Undefined` at the top of
the code that uses it: the function, or the closure that alone uses it (a slot used
only inside an arrow function, its parameters included, lives in that Rust closure; a
slot several pieces of code use lives in the innermost one that covers them all).
Parameters are the Rust parameters; an `ExecutionContext` or `CallHandler` parameter
is typed as one (`s0: Arc<ExecutionContext>`), and `ContextRequest{param: 0}` prints
`s0.request()`. Declaring every slot up front instead of at its first `Store` costs one
`Value::Undefined` per slot and keeps the printer from having to prove where a slot is
first written; `unused_assignments` is allowed in the generated file for it.

**Closures.** An arrow function is printed as a Rust closure where it is used (an
`Iterate` callback, or each `CallClosure` of a `const f = () => ...`), so it borrows
the slots it uses only while it runs, like the VM's closures that run on the frame.
The arguments of a `CallClosure` are computed into `let`s first, so the closure never
borrows a slot an argument reads. An RxJS operator's callback (`RxPipe`) runs after the
method returned, so it is a `move` closure that owns `this` and a copy of every slot
it reads that lives outside it. LIR does not list those captures: the printer finds
them from the closure's slot reads (its code and its nested closures'), minus the slots
it declares itself. That is the same set the IR's `captures` listed (the frontend lets
such a callback read only locals that are never assigned again), so no LIR field was
added for a list the code already implies.

**Classes.** A class is a struct with a field per `lir::Class::fields` entry
(`f_<name>: Field`) and one per dependency its code calls: `d<i>: Arc<T>` where a
`Call` names a method of class `T` through dependency `i` (the lowering only does that
when every instance gets an instance of `T`), `d<i>: Injected` where a `CallByName` goes
through it. A dependency nothing calls is not held (a value is a field already;
`Reflector` is read through the context). Methods keep their names (`snake_case` of the
method's name, unique per class), so the generated code still reads like the source.

**Enhancers** are made once each (`let e3: pipeline::Pipe = ...;`) and cloned into every
route that lists them. LIR expands the global ones into every route; two equal
`lir::Enhancer`s name the same container instance (or the same `new X()`), so sharing
the closure is what the native backend did before for the global ones, and it keeps the
generated file from growing with routes × global enhancers.

Rejected:

- **Generated Rust that mirrors the stack machine** (a `Vec<Value>` per call, one
  statement per instruction). Trivial to print, but every value would go through a
  vector, rustc could not keep values in registers, and the code would no longer read
  like the source. The expression stack costs one small function (`flush`) and gives
  back what the IR printer produced.
- **Running the VM in native binaries** (the engine with the program compiled in). That
  is the engine; the native backend exists to compile handler code.
- **Keeping the IR printer and diffing it against the VM in tests.** Two lowerings that
  agree on today's tests can still disagree on tomorrow's code; one lowering cannot.
- **Adding local names, dependency shapes or capture lists to LIR.** They would make
  the generated code a little nicer or the printer a little shorter, but they are
  derivable (shapes and captures) or cosmetic (names), every engine payload would carry
  them, and each would be an LIR version change with no change in behaviour.

### The engine binary

`nest-ultrafast-engine` is a workspace crate with a binary of the same name: the
runtime (all of it, packages included), the VM and the payload reader. `cargo build
--release -p nest-ultrafast-engine` builds it (`node difftest/run.mjs`, and
`node corpus/run.mjs` unless `--mode native`, do this first); a CLI of the checkout uses
`target/release/nest-ultrafast-engine` there, an installed one the engine in its own
package ([How the CLI finds its parts](#how-the-cli-finds-its-parts)), and either one
`NEST_ULTRAFAST_ENGINE` if it is set. There is no silent fallback: a missing
engine, an engine of another LIR version or a file that is not an engine fails the build
with a message that says which, after the application's own diagnostics (an unsupported
app reports its `NUxxxx` codes with or without an engine). A missing engine at the
default location reads
``cannot find the nest-ultrafast engine at <path>: build it with `cargo build --release -p nest-ultrafast-engine`, or set NEST_ULTRAFAST_ENGINE to an engine binary (or build with `--native`, which compiles the application with cargo instead)``.
Run without a program attached, the engine says so and exits 1.

### The payload format

```text
[ engine ][ zero padding ][ program (LIR JSON) ][ trailer, 32 bytes ][ code signature (macOS) ]

trailer, little-endian:  0..8 program length | 8..16 FNV-1a 64 checksum | 16..20 LIR version
                         20..24 payload format version | 24..32 magic "NUAPPLIR"
```

The engine reads its file (`std::env::current_exe()`) from the end: the trailer, then
the program before it. Appending needs no knowledge of the engine's layout, works the
same for Mach-O, ELF and PE, and building is a copy plus an append. The checksum
catches truncation and corruption (a half-copied file), not tampering: the code
signature protects the whole file. `payload::find` reports a missing trailer, a corrupt
one, a checksum mismatch and another LIR version separately (unit tests for each).

**No trailer or a damaged one.** Without the magic, the last 32 bytes are whatever the
file ends with: on an engine alone, the end of what its linker wrote last (the string
table before the signature on macOS, section headers on Linux). So a near-match of the
magic, or a length or version field out of range, says nothing on its own: those bytes
are arbitrary, and calling them a damaged trailer would turn a plain engine into a
"corrupt" one by accident. What does identify a trailer whose magic alone is damaged is
the rest of it agreeing with the file: this payload format version, a length that fits,
and an FNV-1a 64 checksum that matches the bytes that length points to, 96 bits that
arbitrary bytes match with negligible probability. `find` reports that case as
corrupt ("the trailer's magic is damaged"), and everything else without the magic as no
application. The format cannot do better than that: a trailer damaged in its magic
*and* elsewhere (the checksum, the length, the program) is indistinguishable from no
trailer and is reported as one. With the magic intact, a format version, length or
checksum that does not check out is already reported as corrupt, and another LIR
version as such.

**macOS code signatures**, verified on this arm64 Mac (macOS 27, `codesign` of the
system):

- The linker signs the engine ad hoc (`flags=0x20002(adhoc,linker-signed)`). Appending
  bytes leaves the binary runnable, because the kernel checks the pages it maps and the
  payload is in none, but `codesign -v` then fails with "main executable failed strict
  validation", and `codesign -s - -f` refuses to sign it again for the same reason: the
  last segment, `__LINKEDIT`, no longer reaches the end of the file. An unverifiable
  binary cannot be notarized or re-signed, so that is not good enough to ship.
- `payload::attach` therefore removes the engine's signature (the `LC_CODE_SIGNATURE`
  command and its data, as `codesign --remove-signature` does), appends padding,
  program and trailer, and grows `__LINKEDIT` (file size, and memory size rounded up to
  16 KB pages) to the new end. The CLI then runs `codesign --sign - --force`: the new
  signature covers the program too, `codesign -v --strict` passes
  (`flags=0x2(adhoc)`), and the binary runs.
- `codesign` writes the signature after `__LINKEDIT`'s old end, so on a signed Mach-O the
  program no longer ends at the end of the file: `find` takes the end from the
  `LC_CODE_SIGNATURE` offset (and skips zero padding a signer adds; `attach` aligns the
  trailer's end to 16 bytes, where `codesign` puts the signature).
- The CLI writes a new file and renames it over `dist/app`: macOS caches the signature
  of a file it has run, and rewriting that file in place gets the next run killed.
- The first run of any freshly signed binary takes about 270 ms on this Mac (the
  system's first-launch check; the native backend's binaries pay it too); later starts
  take 3 to 5 ms to the first accepted connection.

Rejected for now: **a Mach-O/ELF/PE section** for the program (what Node's single
executable applications inject with `postject`). It survives signing without the
`__LINKEDIT` step, but needs a writer per object format and a section reserved in the
engine, where the trailer is one format for all three. If notarization (M8) needs it,
only `attach`/`find` change.

### Guards, interceptors, pipes and entities

LIR 2 carries the request pipeline the way `pipeline::run` takes it:

- **Enhancer lists per route.** `Route::guards` and `Route::interceptors`, and each
  parameter's `pipes`, are complete and in Nest's order: the `APP_*` providers (in the
  container's module order), then `app.useGlobal*()`, then the controller's, then the
  handler's (and the parameter's own pipes; `@Headers()` gets none, not even the global
  ones). The lowering expands the global ones into every route, so a backend builds each
  route from its own lists and never re-derives Nest's order. Expanding costs nothing at
  run time: an enhancer is data that names a shared instance.
- **What an enhancer is.** A parse pipe, `ValidationPipe` (with its options),
  `ClassSerializerInterceptor`, `Class` (the container's instance of an application
  class in a module, as an injectable or as an `APP_*` provider), `Instance` (a
  `new X()`, created once at startup in the order the native backend creates them,
  before the container), or `Package` (an enhancer class of a package, below). `Class`
  and `Instance` name the method to call (`canActivate`, `intercept`, `transform`) and
  `args`, what each of its parameters gets (`Context`, `Next`, `Value`, `Metadata`,
  `Undefined`). The lowering decides that, as it decides argument evaluation elsewhere,
  so neither backend has to know Nest's enhancer interfaces.
- **The context is not a value.** `ExecutionContext` and `CallHandler` are Rust objects
  of the runtime, not JavaScript values, and the frontend lets code only use them in set
  ways (`context.switchToHttp().getRequest()`, `context.getClass()`,
  `this.reflector.get(key, context.getHandler())`, `next.handle()`). So a function lists
  its `param_kinds`, such a parameter keeps its slot (holding `undefined`), the frame
  holds the object, and dedicated instructions read it: `ContextRequest`,
  `ContextName`, `Reflect` and `Handle`, each naming the parameter's slot. Rejected: a
  host-object variant of `Value` that could hold them. It would let them flow anywhere a
  value can, which neither the frontend nor the native backend's types allow, and
  every `Value` match in the runtime would have to handle it.
- **Entities.** A class created with `new` has a constructor function (the field
  initializers, defined with `Define` or assigned with `Set` as
  `useDefineForClassFields` says, then the constructor's body; what it returns is
  dropped), getters, and `@Transform()` functions, and the class-transformer metadata
  that applies to `instanceToPlain`, already filtered by the lowering. Their code has an
  `entity` instead of a `class`: `This` pushes the instance, a JavaScript object of the
  runtime's `js::Class`. The engine makes that `js::Class` at startup, with getters and
  transforms that call back into the VM; for that, `js::Getter` and `js::Transform` are
  `&'static dyn Fn` rather than function pointers (the native backend passes a reference
  to the generated function).

### Packages in engine mode

The packages go through the same registries as in the native backend, one module per
package on each side, and the core never names one:

- The translator's package module (`crates/nest-ultrafast-translate/src/packages/`)
  writes what the package contributes as data: each package class's factory data, the
  `onModuleInit` middleware's configuration (`Package::layers`), and what the whole
  program contributes (`Package::data`: the `@OnEvent()` listeners). For the native
  backend the same module prints that data, and only that data, as Rust
  (`rust_factory`, `rust_layers`, `rust_enhancer`, `rust_items`).
- The program lists the packages it uses (`packages`, by specifier), the package
  classes after the application's in the graph (`package_classes`, each with its
  package, its name and its factory data, or none for a class that is only a token),
  the middleware in hook order (`bootstrap.layers`) and package enhancers
  (`Enhancer::Package`).
- The engine links every supported package (it is built before any application
  exists). Its package module of the same specifier
  (`crates/nest-ultrafast-engine/src/packages/`) turns the data into the runtime's
  `di::Factory`s, `Layer`s and interceptors: exactly what the generated `main()` of the
  native backend builds from the same runtime functions.
- The data's shapes live in `nest_ultrafast_lir::packages`, one module per package,
  with `deny_unknown_fields`: the writer and the reader share one definition, and a
  change of a shape is a change of `LIR_VERSION`. The `Program` type itself only holds
  JSON values there, so adding a package adds a module on each side, not a variant to
  the core types. Rejected: **a typed variant per package in `Program`** (the LIR core
  would name every package, against the rule that only the registries do); **passing
  the frontend's option JSON through** (the engine would then depend on the IR's format
  and version, which LIR exists to hide).

### What the engine runs today

Everything the native backend runs: in difftest, all 101 apps match real Nest in engine
mode (6555/6555 cases at `976d5ea` (M24), the database apps with their statement logs and table
dumps included; [difftest.md](difftest.md#current-result) lists every app with the
milestone that added it), and so do
the 16 wiring errors, the 5 shutdown scenarios, the 6 checks of Observe's log lines, the 116
startup scenarios, the 15 runs of the application's `Logger` lines, the 9 scheduler
scenarios, the 1,229 rows over raw sockets, and for gateways the 428 rows on ws and the 178 on
Socket.IO (`node difftest/run.mjs`, `difftest/wiring.mjs`,
`difftest/shutdown.mjs`, `difftest/observe.mjs`, `difftest/startup.mjs`, `difftest/logs.mjs`,
`difftest/schedule.mjs`, `difftest/wire.mjs`, `difftest/ws.mjs`, `difftest/io.mjs`,
engine mode by default; `--native` runs the same checks on the native build). In the corpus, the
same 21 of 39 nestjs/nest samples build and the same 7 match in both modes, and the 18
others stop with identical located diagnostics ([corpus/README.md](../corpus/README.md)),
measured at `976d5ea`; `check` passes for the same 21.
None of the 42 apps of the real-app corpus gets that far yet: the 40 that install all stop
in the frontend, 24 of them in their modules, measured at `795de70`
([corpus/real/README.md](../corpus/real/README.md#results)).
`NU0011` remains for what LIR cannot express, in both modes: an arrow function used as
a value, a callback that is not an arrow function, a call of a method that takes an
`ExecutionContext` or a `CallHandler`, and a package whose middleware the lowering
cannot describe. The frontend already rejects the first three in applications (and the
native backend could not compile them when it still read the IR) and every supported
package describes its middleware, so today it is a guard against a gap between the
layers, tested on hand-written IR.

### Numbers

The engine binary is 13,710,736 B at `8d365b7` (M17b, released in 0.14.0), against 13,626,096 B at
`40bf871` (M18, 0.13.0's code), so +84,640 B (0.62%) for jobs made at run time and Node's
timer globals (33,584 B of it for the timers' `Timeout` state and crash path, measured at
`1fc0517`; the rest for cron's constructor, release switches, the luxon `DateTime` subset and
the registry's run-time entries; within the scope report's estimate of under 100 KB, with
no new crate and the Rust version still 1.89); each a clean
`cargo build --release --locked -p nest-ultrafast-engine` into an empty target directory,
Apple M5, rustc 1.98.1, 2026-12-22 (the M17b build took 61 s). M18 had added 67,600 B
(0.5%) to 13,558,496 B at `b5f812d` (0.12.0) for Nest core from 12.0.0 (the `releases`
switches, the older releases' Logger, 404 and exception paths, and content-type 1.0.5's
port). Prisma's query compiler, the file-type
detector and cron's zone data are included ([file-type](#file-type-m16b)); M17 measured
13,558,512 B at `8edcd0e` (before the version bump), up 569,072 B from 12,989,440 B at
`fa56d18` (0.11.1's code) for @nestjs/schedule and @nestjs/throttler, and M16b
12,989,408 B at `6102550`. An engine-mode `dist/app` is that engine plus the
application's program appended ([The payload format](#the-payload-format)), so its size
hardly depends on the app: it carries the whole runtime, every supported package and the
JSON reader, where a `--native` binary links only what the app's code reaches. The engine
build is the frontend plus lowering, copying, appending and signing, the same for every
app, and needs no Rust toolchain.

On the [benchmark](benchmarks.md)'s database apps
([2026-12-17-374c06a-db](../bench/results/2026-12-17-374c06a-db.md), Apple M5, release CLI) an
engine binary was 12.30 to 12.38 MiB and a native one 3.07 to 9.58 MiB; an engine build took
0.64 to 0.75 s, a native one 15 to 51 s cold and 1.4 to 2.1 s as a rebuild. The numbers
measured at M6, before the engine carried Prisma (engine apps 2,776,288 to 2,826,448 B,
native ones 1,410,592 to 1,677,536 B), and the native backend's output before and after it
moved onto LIR are in [history/measurements.md](history/measurements.md#engine-and-native-at-m6).

### Rejected alternatives

- **Installing a Rust toolchain on demand** (rustup in the CLI). The user still waits
  for a toolchain download of hundreds of MB and for a cold compile per app and target
  (6 s here for the smallest app), the build depends on a network and a C linker, and
  cross builds need target toolchains. The engine needs none of that.
- **Engine only** (dropping the native backend). The native build is smaller, runs
  handler code without an interpreter, and is the reference the engine was checked
  against while it was built. Once both backends print from one lowering, keeping it
  costs one printer.
- **A tree-walking interpreter** over the IR (or an AST of it). It would interpret the
  frontend's format directly, so the runtime binary would depend on the IR and its
  version instead of a format of its own, and every node would be a recursive call.
  Suspending at `await` in the middle of a recursive evaluation needs either a Rust
  `async` recursion per node or a continuation per node; with stack code, a frame is
  just a loop's locals (a slot vector, an operand stack, a block stack) inside one
  `async` block. Stack code is also what a later register machine or a JIT would start
  from.
- **Embedding a JavaScript engine** (QuickJS, Boa, V8) and running the compiled
  JavaScript. Then Nest's and Express's own code would run in it, or be reimplemented as
  host objects for it: either shipping Node again (V8 alone is tens of MB) or a second
  implementation of the semantics the runtime already reproduces and difftests. The
  translator's guarantee, a located diagnostic for everything it does not reproduce,
  also needs a closed subset, which an embedded engine does not give.

## Distribution

Since M8 nest-ultrafast is meant to be installed as a devDependency of the NestJS app,
so that a Nest developer changes only the build command and needs no Rust toolchain:

```sh
npm i -D nest-ultrafast
npx nest-ultrafast build     # dist/app
```

Version 0.1.0 of all seven packages was published on npm on 2026-12-14, by hand
([history/milestones.md](history/milestones.md#the-first-release-as-it-went)); every
later version (0.1.1 on) went out through the release workflow with npm provenance, as
[releasing.md](releasing.md) describes.

### The packages

| Package | Contents | Selected by |
|---|---|---|
| `nest-ultrafast` | `bin/nest-ultrafast.mjs` (the launcher), `lib/platform.mjs` and `lib/platforms.json` (which package is this machine's), `frontend/` (`index.mjs` and `lib/`, nothing else), README, LICENSE; depends on `typescript` | the app's `package.json` |
| `@nest-ultrafast/<platform>` | `bin/nest-ultrafast` (the CLI) and `bin/nest-ultrafast-engine` (the engine), README, LICENSE; `os`, `cpu` and on Linux `libc` fields | npm, as an optional dependency of `nest-ultrafast` |

The platforms are `darwin-arm64`, `darwin-x64`, `linux-x64-gnu`, `linux-arm64-gnu`,
`linux-x64-musl` and `linux-arm64-musl` (Rust targets `aarch64-apple-darwin`,
`x86_64-apple-darwin`, `{x86_64,aarch64}-unknown-linux-gnu` and
`{x86_64,aarch64}-unknown-linux-musl`). The one table of them is
`npm/nest-ultrafast/lib/platforms.json`: the launcher reads it at run time and the pack
script builds the packages and the main package's `optionalDependencies` from it. The
main package lists all six; npm downloads only the one whose `os`/`cpu`/`libc` match the
machine (the same way as esbuild, Biome and SWC). The package sizes measured on the first
packs (M8, before the engine carried Prisma) are in
[history/measurements.md](history/measurements.md#the-first-npm-packs-m8).

macOS engines are built and signed (ad hoc, by the linker) on macOS, one per cpu:
[the payload code](#the-payload-format) handles a thin 64-bit Mach-O only, so there is no
universal binary. The musl builds are static (no loader), so they also run on Alpine,
distroless and `FROM scratch` images; the glibc builds are for ordinary Linux hosts and
CI runners, where npm picks them.

**Windows (`win32-x64`) is not a platform.** The runtime's shutdown-signal code is
a stub there: `enableShutdownHooks()` would compile and the hooks would silently never
run, a difference from Nest the project does not allow without a diagnostic. The output
is also named `dist/app` without `.exe`. The launcher says so on Windows and points at
WSL2 (where the Linux packages work) or Docker; a port is planned.

### The launcher

`npx nest-ultrafast <args>` runs `bin/nest-ultrafast.mjs` of the main package. It
computes the platform name from `process.platform` and `process.arch`, and on Linux
the C library the way npm does when it checks a package's `libc` field
(npm-install-checks: `/usr/bin/ldd` mentions `musl` or `GNU C Library`; without that
file, Node's diagnostic report has `glibcVersionRuntime` or a `ld-musl` shared object),
so it looks for the package npm installed. It resolves
`@nest-ultrafast/<platform>/package.json` from its own location and runs
`bin/nest-ultrafast` of that package with the same arguments, stdio inherited, and
exits with the CLI's status. It does not pass anything else: the CLI finds its parts
itself. Each failure is a message and exit status 2 (the environment, where 1 is an
application nest-ultrafast cannot build): Windows, a platform without a package (the
message lists the six), a Linux whose C library cannot be told, the platform package
not installed (`--omit=optional`, or a `node_modules` copied from another machine), or
a package without its binary. `node --test npm/test/launcher.test.mjs` plays each
machine.

### How the CLI finds its parts

The CLI needs the frontend, the engine and, for `--native`, the runtime crate. Until M8
their paths were compiled in (`CARGO_MANIFEST_DIR`-relative), which in a binary built on
a CI runner names the runner's checkout. Now `crates/nest-ultrafast-cli/src/paths.rs`
decides at run time from where its own binary is (`current_exe`, symlinks resolved):

1. `NEST_ULTRAFAST_FRONTEND`, `NEST_ULTRAFAST_ENGINE`, `NEST_ULTRAFAST_RUNTIME`, when set,
   win. One that names no file is an error, never replaced by a default.
2. **Installed**: the binary is `bin/nest-ultrafast` and `../package.json` names an
   `@nest-ultrafast/` package. The engine is `bin/nest-ultrafast-engine` next to it. The
   frontend is `frontend/index.mjs` of the `nest-ultrafast` package Node would resolve
   from the platform package: the nearest ancestor's `node_modules/nest-ultrafast`. That
   covers npm's hoisted layout (`node_modules/@nest-ultrafast/<p>` next to
   `node_modules/nest-ultrafast`), its nested one
   (`node_modules/nest-ultrafast/node_modules/@nest-ultrafast/<p>`) and pnpm's
   (`node_modules/.pnpm/...` inside the app's `node_modules`, whose
   `node_modules/nest-ultrafast` the walk reaches); npm and pnpm were tried with a local
   registry. The main package must have the CLI's version, or the build stops and says
   both versions.
3. **Checkout**: the repository the binary was compiled in, if its `frontend/index.mjs`
   is still there: `frontend/`, `crates/nest-ultrafast-runtime`,
   `target/release/nest-ultrafast-engine`, as before. `cargo run` and difftest use this.
4. **Detached** (a binary copied anywhere else): each part needs its variable; the error
   says so.

Because the CLI finds them itself, `node_modules/@nest-ultrafast/<p>/bin/nest-ultrafast
build` works without the launcher, and a launcher bug cannot hand it the wrong frontend.

### TypeScript

The main package depends on `typescript` at exactly the version the frontend is tested
with (`frontend/package.json`, 6.0.3, copied by the pack script). The frontend imports it
from its own location, so Node finds that version: hoisted to the app's `node_modules`
when the app has the same one or none, nested under `node_modules/nest-ultrafast/`
otherwise. The app's own `typescript` is never used to read the app; the app's
`@nestjs/*` types and package versions still come from the app's `node_modules`.

### `--native` from an npm install

The npm packages do not ship the runtime crate's Rust sources, so `--native` from an
installed CLI stops (after the app's own diagnostics) with: build without `--native`, or
from a checkout (`cargo run --release -p nest-ultrafast-cli -- build --native --app
<dir>`), or set `NEST_ULTRAFAST_RUNTIME` to a checkout's `crates/nest-ultrafast-runtime`.
Shipping them would take a rewritten, self-contained manifest (the runtime's
`Cargo.toml` inherits from the workspace), the `nest-ultrafast-lir` crate and a lockfile
in the main package, and a second build path to test on every release, for users who
by definition have Rust and can clone the repository. Publishing the runtime to
crates.io is the better route if `--native` from npm is wanted later.

### Cross builds (`--target`) and `check`

An engine build only appends the program to a copy of an engine, and the program (LIR)
is the same for every platform. So `build --target <platform>` needs nothing but the
target's engine: `crates/nest-ultrafast-cli/src/target.rs` reads the same
`platforms.json` (compiled in) for the six names, and `paths.rs` takes the engine from
`NEST_ULTRAFAST_ENGINE`, else this platform's own engine when the target is this
platform, else `bin/nest-ultrafast-engine` of the installed `@nest-ultrafast/<target>`
package (the same ancestor walk as for the main package, at the CLI's version), else in
a checkout `target/<rust triple>/release/nest-ultrafast-engine`. Whichever file it is,
its header must say it is an executable of the target (Mach-O cpu; ELF machine and
loader, `ld-linux` for glibc and none or `ld-musl` for musl), or the build stops before
writing: a wrong file never becomes an application for another platform, and a musl
engine is not used for a `-gnu` target. A Mach-O output must be signed, and only macOS
has `codesign`, so `darwin-*` targets are built on macOS. `--target` and `--native` do
not combine: the cargo build compiles for its host.

npm installs only the platform package of the machine, and refuses another one as a
direct dependency (`EBADPLATFORM`; `--os`/`--cpu`/`--libc` apply to optional
dependencies only). `npm i --no-save --force @nest-ultrafast/<target>@<version>` is the
one form that installs it without changing `package.json` or the lockfile, and the
CLI's error names it with the exact version. The packages stay one per platform for the
reason in [Rejected alternatives](#rejected-alternatives-1): a package with every
platform's binaries would make every install download all six.

`nest-ultrafast check` is `build` up to the point where it would look for an engine:
`build::analyze` (frontend, wiring check, lowering) and the Rust `--native` would print,
then a one-line summary. It shares that function with `build`, so the diagnostics are
the same bytes, and it needs no engine, so it works wherever the frontend runs. Exit
status 0, 1 (diagnostics) or 2 (no application, no Node.js, no frontend).

### Versions

The Cargo workspace version (`[workspace.package] version` in `Cargo.toml`) is the only
version: the CLI and the engine print it, and `scripts/npm/pack.mjs` writes it into every
`package.json`. All seven packages are released together at that version, the main
package pins each platform package at exactly it, and the CLI refuses a main package of
another version. The first release is **0.1.0** (0.0.1 was the unreleased checkout),
published 2026-12-14.

### Packing and testing

```sh
cargo build --release -p nest-ultrafast-cli -p nest-ultrafast-engine
mkdir -p dist-bin/darwin-arm64
cp target/release/nest-ultrafast target/release/nest-ultrafast-engine dist-bin/darwin-arm64/
node scripts/npm/pack.mjs [--bin-dir dist-bin] [--out target/npm] [--platforms all|<a>,<b>]
```

`pack.mjs` reads `<bin-dir>/<platform>/{nest-ultrafast,nest-ultrafast-engine}` (by default
every platform directory present; `--platforms all` requires all six, an unknown
directory name is an error), checks that each binary is an executable of its platform
(Mach-O or ELF, cpu, and for Linux a glibc loader or none for musl; a universal Mach-O
or a Windows binary is refused), runs the CLI's `--version` when it can run on this
machine, assembles the packages in `<out>/packages/` and runs `npm pack` for each. It
writes `<out>/manifest.json` with the tarballs in publish order: the platform packages,
then `nest-ultrafast`. `scripts/npm/registry.mjs start|publish|stop --dir <scratch>`
runs a throwaway verdaccio (pinned to a stable release) where `nest-ultrafast` and
`@nest-ultrafast/*` exist only locally and every other package is proxied from npmjs;
a fresh app then installs with `npm i -D nest-ultrafast --registry
http://127.0.0.1:4875/`.

### Rejected alternatives

- **A postinstall script that downloads the binary** (the older esbuild and Prisma
  way). It fails under `--ignore-scripts`, which security-minded installs and some CI
  use, and needs network access to a second host at install time, which registry
  mirrors and corporate proxies do not give. Optional dependencies are plain registry
  packages.
- **One package with every platform's binaries.** About 33 MB unpacked for six
  platforms, all downloaded by every install, to use one.
- **The launcher passing paths in environment variables.** Then the platform binary
  could not run on its own, and the variables would be a second way to find each part,
  hiding a broken lookup in the common path. They stay for overrides only.
- **The compiled-in checkout paths** (what M7 had). They name the build machine's
  directories; a binary built on CI would look for the runner's checkout.
- **The frontend in each platform package.** Six copies of the same JavaScript, and
  `typescript` would become a dependency of binary packages; it belongs with the other
  JavaScript, in the main package.
- **The app's own TypeScript.** The frontend's facts depend on the checker's behaviour
  and API, and it is tested with one version. An app on TypeScript 5 would get a reader
  nobody tested; npm already installs two versions side by side when they differ. What
  differs for such an app is mostly how its tsconfig is read, and that the frontend
  reproduces from the installed major ([frontend](#frontend-facts-about-the-typescript-program)).
- **Only musl builds for Linux** (they are static and run on glibc systems too). The
  glibc builds are what the CI's difftest runs on, and musl's allocator is known to be
  slower for multi-threaded servers (not measured here), so glibc hosts get glibc
  binaries and Alpine, distroless and scratch get the static ones.
- **A universal macOS binary.** The payload code handles thin Mach-O only, and one cpu's
  download is half the size.

## Why an IR boundary

The frontend and the translator meet at a versioned JSON document (`irVersion`, currently
38; what each version added:
[history/milestones.md](history/milestones.md#ir-versions)). On the Rust side it is
defined in `crates/nest-ultrafast-translate/src/ir.rs` with
`deny_unknown_fields`.

- **Each half can be replaced.** The TypeScript reader can move to another TypeScript
  implementation without touching the Rust side, and the code generator can change
  without touching the TypeScript side.
- **Each half can be tested alone.** `crates/nest-ultrafast-translate/tests/codegen.rs`
  feeds a hand-written IR document to the code generator. No Node is involved.
- **`--emit` shows the boundary.** It prints the IR and the lowered program (LIR), or
  with `--native` the IR and the generated Rust, so the output of each stage can be
  inspected.
- A breaking IR change bumps `IR_VERSION` in both `frontend/index.mjs` and `ir.rs`.
  The translator refuses a mismatched version.

## Why TypeScript 6

The frontend depends on `typescript` **6.0.3**, pinned exactly in
`frontend/package.json`. It needs the programmatic compiler API: `ts.createProgram`,
the type checker for symbol resolution, and `ts.getDecorators`. TypeScript 7 (the
native port) drops that JavaScript API. 6.x is the last line that has it, so the version
stays pinned until there is a replacement. The IR boundary keeps that switch local to
`frontend/`.

Apps still on TypeScript 5 (24 of the 41 measured real-app corpus apps) are read with
this TypeScript but with TypeScript 5's tsconfig rules (the `TYPESCRIPT_5` table in
`frontend/lib/project.mjs`), chosen from the TypeScript the app installs: the defaults
TypeScript 6 changed (`strict`, `types`, `esModuleInterop`, module resolution, the
inferred `rootDir`) are what stopped those apps, not the checker. Rejected: loading the
app's own TypeScript 5 (see [Distribution](#rejected-alternatives-1)), and asking users
to edit their tsconfig (not drop-in). What remains is a checker difference no option
turns off (one corpus app), which the diagnostic's help names; TypeScript 4 apps get
TypeScript 6's rules (none in the corpus, no compiler to prove a table against).

## Why JavaScript semantics live in the runtime

A handler's result becomes the response body through JavaScript itself. Nest's Express
adapter sends `res.json(body)` for objects and `res.send(String(body))` for everything
else, so the exact bytes depend on JavaScript's `String()` and `JSON.stringify`:

- number formatting (`1e21` → `1e+21`, `1.234e-7`, `-0` → `0`),
- object key order (integer-like keys come first: `{"10":…,"name":…}`),
- string escaping, and UTF-16 (`'🦀'.length` is 2; a lone surrogate from a JSON body is
  `\ud800` in JSON but U+FFFD in text).

In M0 handlers returned literals, so the frontend stringified them in Node at build
time. Since M1 the values come from the request, so these rules run in the binary:
`crates/nest-ultrafast-runtime/src/js`. They are re-implemented, which is exactly where
mismatches could hide, so `crates/nest-ultrafast-runtime/tests/js_semantics.rs` runs the
same inputs through a real Node.js process and compares: thousands of generated doubles
for `String(n)`, `Number(s)` on generated strings, `JSON.parse` (results and error
messages) on generated malformed JSON, `JSON.stringify` of every control character and
of surrogates, property order, `+`/`===`/`!`/`-` over a table of values, Node's
`querystring.parse`, `decodeURIComponent`, and body-parser's urlencoded parser.

Property names that a prototype provides (`toString`, `constructor`, `toUpperCase`, ...)
are rejected at build time (`NU0004`). The runtime only models own properties and
`length`, so reading any other name could otherwise differ from JavaScript.
