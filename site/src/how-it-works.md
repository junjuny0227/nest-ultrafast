---
title: How it works
description: The nest-ultrafast pipeline from TypeScript to a native binary - the frontend, the JSON IR, the translator, the runtime, dependency injection and the package layer.
---

# How it works

`nest-ultrafast build --app <dir>` runs three stages, and `crates/nest-ultrafast-cli` is only glue between them:

1. **frontend** (`frontend/`, Node.js) reads the application with the TypeScript compiler API and prints either the IR or a list of diagnostics as JSON.
2. **translate** (`crates/nest-ultrafast-translate`) parses the IR, checks the wiring and applies Nest's semantics once by lowering it to **LIR** (the lowered program).
3. **attach** appends the encoded LIR to a copy of a prebuilt **engine** and writes `<app>/dist/app`, with no Rust compiler involved. See [Engine mode](#engine-mode).

`nest-ultrafast build --native` (the default until M7) replaces stage 3: the translator prints LIR as one Rust source file, and cargo builds the generated crate in `<app>/.nest-ultrafast/` against `crates/nest-ultrafast-runtime` and copies the binary to `<app>/dist/app`.

```txt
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
 JSON IR              versioned (irVersion 38), crates/nest-ultrafast-translate/src/ir.rs
        │
        ▼
 nest-ultrafast-translate  Nest semantics without JS evaluation:
        │             path joining, status codes, @Header order, exceptions, route order;
        │             DI wiring checked with the runtime's container (NU0009);
        │             everything lowered once (lower.rs): routes, the DI graph, enhancers,
        │             and every method body as stack code over the runtime's operations
        │             └─ nothing to lower it to ──► NU0011, in both modes
        ▼
 LIR                  versioned (lirVersion 32), crates/nest-ultrafast-lir
        │
        ├─► engine backend      lir::encode, appended to a copy of the prebuilt engine
        │   (the default)       (the whole runtime + a bytecode VM), signed again on macOS
        │                       ──► <app>/dist/app: the engine with the app's program
        │
        └─► native backend      codegen.rs prints LIR as Rust (<app>/.nest-ultrafast/),
            (--native)          cargo build links nest-ultrafast-runtime
                                ──► <app>/dist/app: native executable
```

The runtime (hyper; Express 5 routing, body parsing and `res.send`; Nest pipes, `ValidationPipe`, guards, interceptors and exceptions; the DI container; JavaScript values, promises and `console.log`) is the same in both: the engine contains it, a native binary links it.

Each layer owns one kind of knowledge, so when a behavior is wrong there is one place to fix it.

## Frontend: facts about the program

- Loads the project the way `nest build` and `nest start` do (`nest-cli.json` or the Nest monorepo workspace, `tsConfigPath`, solution-style tsconfigs, the entry `nest start` runs; [`NU0008`](./diagnostics#nu0008)) and runs a **full type check** with its own TypeScript 6.0.3. A program that `tsc` rejects is reported as `NU0000` and is not translated. Since 0.3.0, an app that installs TypeScript 5 has its tsconfig read with TypeScript 5's defaults and rules, since those defaults, not the checker, are what TypeScript 6 changed for it ([`NU0000`](./diagnostics#nu0000)). The CLI runs the frontend with a 16 GB heap limit, which `NEST_ULTRAFAST_NODE_OPTIONS` replaces.
- Identifies decorators and `NestFactory` by **symbol resolution**, by where the symbol is declared (`@nestjs/common`, `@nestjs/core`), not by its local name. `import { Get as Read }` works, and a local function named `Get` is not mistaken for Nest's.
- Records each dependency's **token** the way TypeScript writes it into `design:paramtypes`, or what `@Inject(token)` names.
- Records **what a class reference evaluates to while decorators run**: it walks the files from the entry file the way Node loads them, and marks a reference to a class whose file is still loading as `undefined` (CommonJS) or a `ReferenceError` (an ES module). That is how circular imports break Nest apps, and what Nest's errors for them report.
- Reads each method body into IR statements: a faithful transcription of a JavaScript subset, not an evaluation. Since M10 it rewrites destructuring, parameter defaults and `?.` into plain reads of hidden locals (the order of evaluation kept), reads a class that extends another class of the application as one class (each base's fields and constructor body at its `super(...)`), and checks that what decorators and module-level values read already exists when Node runs them.
- Does **not** interpret those facts. It does not join `@Controller('/items/')` with `@Put('/one/')`, and it does not decide which `@Header` wins. The raw facts go into the IR.

## The IR boundary

The frontend and the translator meet at a versioned JSON document (`irVersion`, currently 40; M10 added versions 13 to 17, M11 versions 18 to 21, M12 version 22, one node for every standard library call, M14 version 23, M15 version 24, M16 versions 25 to 29, M16b version 30, M18 version 31, M17b version 32, M19 version 33, M21 version 34, M22 version 35 M23 versions 36 to 38 and M24, on `main`, versions 39 and 40; M17 and M20 changed none), defined on the Rust side in `crates/nest-ultrafast-translate/src/ir.rs` with `deny_unknown_fields`. A breaking change bumps the version in both halves, and the translator refuses a mismatched one.

- **Each half can be replaced.** The TypeScript reader can move to another TypeScript implementation without touching the Rust side.
- **Each half can be tested alone.** `tests/codegen.rs` feeds a hand-written IR document to the code generator; no Node is involved.
- **`--emit` shows the boundary.** It prints the IR and the LIR (with `--native`, the IR and the generated Rust).

The frontend pins **TypeScript 6.0.3**: it needs the programmatic compiler API (`ts.createProgram`, the type checker, `ts.getDecorators`), which TypeScript 7, the native port, drops.

## Translate: Nest semantics

`nest.rs` holds the Nest rules that need no JavaScript evaluation: path joining, default status codes, `@Header` order, the built-in exceptions, which request part each parameter decorator reads, the global prefix and its exclusions, and the registration order. `wiring.rs` resolves the module graph with the runtime's own container. `lower.rs` then writes down everything that decides *what* the application does, once, as LIR: the routes in the order Express sees them, the dependency injection graph, the guards, interceptors and pipes of each route in Nest's order, and every method body as **stack code with one instruction per JavaScript operation** (`load`, `binary`, `template`, `throwBuiltin`, ...), each of which is one call into the runtime.

```ts [difftest/apps/params/src/users.controller.ts, lines 26-33]
@Delete(':id')
@HttpCode(204)
remove(@Param('id', new ParseIntPipe()) id: number) {
  if (id === 0) {
    throw new NotFoundException(`User ${id} not found`);
  }
  return { removed: id };
}
```

```json [nest-ultrafast build --emit (excerpt, formatted)]
{ "name": "UsersController.remove", "params": 1, "locals": 1, "async": false,
  "code": [
    { "op": "load", "slot": 0 },
    { "op": "number", "value": "0.0" },
    { "op": "binary", "operator": "strictEquals" },
    { "op": "if", "then": [
        { "op": "load", "slot": 0 },
        { "op": "template", "quasis": ["User ", " not found"] },
        { "op": "throwBuiltin", "status": 404, "description": "Not Found", "argc": 1 }
      ], "otherwise": [] },
    { "op": "load", "slot": 0 },
    { "op": "object", "entries": [{ "kind": "property", "key": "removed" }] },
    { "op": "return" }
  ] }
```

The native backend (`codegen.rs` and `codegen/body.rs`) reads only LIR. It prints one Rust struct per class and one Rust method per function, turning the stack code back into nested Rust expressions: an instruction that computes a value becomes the expression that computes it, and Rust evaluates arguments left to right, which is the order the stack code pushed them.

```rust [nest-ultrafast build --native --emit (excerpt)]
/// `UsersController.remove()` (src/users.controller.ts:28)
fn remove(self: &Arc<Self>, mut s0: Value) -> Outcome {
    let this = self;
    if (Value::Bool(js::strict_equals(&s0.clone(), &Value::Number(0.0)))).truthy() {
        return Err(Thrown::builtin(404, "Not Found", &[js::template(&["User ", " not found"], &[s0.clone()])?]));
    }
    return Ok(Value::object(vec![("removed", s0.clone())]));
}
```

`===` on numbers, `${id}` through `String()`, the key order of `{ removed: id }`: each is a call into the runtime's `js` module, which follows JavaScript's rules. LIR has slots, not names, so the parameter `id` is `s0`; comments in the generated code point back to the TypeScript source lines. In engine mode, the default, the same stack code (`build --emit` prints it) runs in the engine's VM, one call of the same runtime functions per instruction. `ParseIntPipe` answers `x` with Nest's `{"message":"Validation failed (numeric string is expected)","error":"Bad Request","statusCode":400}`, and the 204 drops the body the way Express does.

## Engine mode

`nest-ultrafast build`, the default build since M7, needs no Rust compiler. The **engine** (`crates/nest-ultrafast-engine`) is the runtime plus a bytecode VM, built once per platform with no application inside. The CLI lowers the app as above, encodes the LIR as JSON and appends it, with a 32-byte trailer, to a copy of the engine; on macOS it signs the result again. At startup the engine reads its own file from the end, checks the program's version and every index, assembles the runtime's container and routes from it and serves. A VM instruction is one call of the same runtime function the native backend's generated code calls, so the runtime gained no engine-specific semantics.

```bash
cargo build --release -p nest-ultrafast-engine     # target/release/nest-ultrafast-engine, once
./target/debug/nest-ultrafast build --app difftest/apps/hello-world
```

- **One lowering, two backends.** Both backends build from the same LIR, so what the lowering cannot express fails either build with the same [`NU0011`](./diagnostics#nu0011), and one never falls back to the other. A difference between the two is a bug in one backend's execution, never two readings of Nest.
- **Versioned.** The build reads the LIR version from the engine binary and refuses an engine of another version; the engine refuses a program of another version, or a damaged payload, before running anything. Run without a program, the engine says so and exits 1.
- **What it runs today.** All 103 difftest apps match real Nest in engine mode (6625/6625 cases at `1c5f27a`, M24, on `main`: the default `nest new` app, the three `@nestjs/config` apps, since 0.3.0 the eight `main.ts` apps, since 0.4.0 the seven apps of M10, since 0.5.0 the three of M11, since 0.6.0 the five of M12, since 0.7.0 the six Postgres and TypeORM apps of M13, since 0.8.0 the four Prisma apps of M14 since 0.9.0 the six bootstrap apps of M15, since 0.10.0 the eleven apps of M16, the four of M17, M18's `params-uuid`, M17b's three, M20's three, M21's four, M22's four, M23's sixteen and M24's `pipe-metadata`, `builder-swc` and `builder-webpack` included), and so do the 16 wiring errors, the 5 shutdown scenarios, the 6 checks of `@nestjs/observe`'s log lines, the 116 startup scenarios, the 15 runs of the application's `Logger` lines, the 9 scheduler scenarios, the 1,229 rows over raw connections and the 429 and 182 rows of gateways on ws and Socket.IO; in the corpus, the same 21 of 39 nestjs/nest samples build and the same 7 match as with `--native`. None of the 42 apps of the [real-app corpus](./verification#the-real-app-corpus) gets that far yet: the 40 that install all stop in the frontend.
- **What it costs.** An engine build takes about as long as the TypeScript frontend (0.64 to 0.75 s for the three database apps of the [benchmark](./benchmarks) at `374c06a`; 0.51 to 0.57 s for the four apps of the [2026-12-13 run](./benchmarks#history-the-2026-12-13-run-without-a-database)) and needs no Rust toolchain. The output is larger, about 2.8 MB instead of 1.4 to 1.7 MB before M9, because the engine carries the whole runtime and every supported package, where a native build links only what the app reaches; since M14 that includes Prisma's query compiler, and the engine is 12,093,904 bytes at `9bd2716` (4,771,552 in 0.7.0), 12,587,680 at `8b6ce48` (M16), 12,989,408 at `6102550` (M16b, whose file-type port added 66,736 bytes), 13,558,512 at `8edcd0e` (M17, whose scheduler and time zone database added 569,072 bytes to the 12,989,440 of `fa56d18`), and 13,626,096 at `40bf871` (M18, whose older Nest releases added 67,600 bytes to the 13,558,496 of 0.12.0). It interprets the program in its VM, so it served 0 to 14% fewer requests per second than the native build on the 2026-12-13 benchmark, the most on the route with the most application code per request.

::: info Opt-in in M6, the default since M7
M6 added engine mode as an opt-in (`--engine`). M7 made it the default build; the cargo path stays as `--native`, and `--engine` is still accepted as a deprecated alias. Since M8 the prebuilt engines come in the npm packages, one per platform, so building for another platform is [picking another engine](./deployment#build-for-another-platform); in a checkout the engine is built there. See the [Roadmap](./roadmap).
:::

## Runtime: Express, Nest and JavaScript

`crates/nest-ultrafast-runtime` is everything observable on the wire, written to match a NestJS 12 app on `@nestjs/platform-express` (Express 5) on Node, and since 0.18.0 (M23) on `@nestjs/platform-fastify` (Fastify 5). The adapter is fixed when the application is built. The two frameworks share nothing about matching, parsing or replying, so Fastify is a module of its own beside Express's; Nest's pipeline, exceptions, logger and container are the same for both:

| Module | Reproduces |
| --- | --- |
| `server.rs` | a hyper HTTP/1.1 server on tokio, dual-stack like Node or on the host `app.listen()` names, header values read as Latin-1, the exit status of a failed start |
| `wire.rs` | (M23, since 0.18.0) the socket under hyper: it follows a request's head and body framing as Node's parser does, answers what Node refuses with Node's bytes, and ends the connection after a refused request, a client that left or an answer that closes it (idle ones stay open, a [known difference](./compatibility#behavior-that-is-not-reproduced)) |
| `payload.rs` | (M23, since 0.18.0) the request body, read when a parser or multer asks for it; no more than that parser's limit is kept, and what nobody reads is dropped as it arrives |
| `fastify/` | (M23, since 0.18.0) Fastify 5: find-my-way's matching, the content type parsers, fast-querystring, `reply.send()`, `listen()`, @fastify/static and @fastify/view with Handlebars |
| `boot.rs` | (M15, since 0.9.0) the application `NestFactory.create()` returns, as a value, and the methods of `app` run where the bootstrap calls them; at `listen()`, the check that each call fixed at build ran once, in order; since M16 Nest's ExceptionsZone around `create()` and the synchronous methods, whose end of the process is a value the entry point exits with |
| `cors.rs` | the `cors` middleware (2.8) of `app.enableCors()` and the `cors` option (since 0.3.0) |
| `settings.rs` | (M15, since 0.9.0) Express's settings: `trust proxy` (proxy-addr, ipaddr.js and forwarded ported), `x-powered-by`, `etag`, `query parser`; the headers application middleware leaves for every later reply |
| `log.rs` | Nest's `Logger`: `ConsoleLogger`'s reading of the arguments, log levels, `bufferLogs`, `useLogger()` (since 0.3.0); since M15 the application's own logger, called as `@nestjs/common` calls it |
| `router.rs`, `path_pattern.rs` | Express 5 matching; path-to-regexp 8 syntax for `setGlobalPrefix()` exclusions |
| `querystring.rs`, `body.rs`, `request.rs` | `req.query`, Nest's default JSON and urlencoded parsers (since M15 also the application's parsers and `rawBody`), what `@Param`/`@Query`/`@Body`/`@Headers` read |
| `pipes.rs`, `pipeline.rs`, `validation.rs` | parse pipes, the router execution context (guards, interceptors, pipes), `ValidationPipe` |
| `exception.rs`, `dispatch.rs`, `express.rs` | `BaseExceptionFilter`, route dispatch and 404s, `res.send` (content types, `ETag`, freshness, `HEAD`); since M10 caught errors and `try`/`catch`/`finally` completions, since M11 their text, exact or refused, and how `util.inspect` prints them |
| `response.rs` | the response object of `@Res()` (M10): Express 5's `status`, headers, `cookie`, `json`, `send`, `end`, `redirect` (with `Accept` negotiation) and `sendStatus` |
| `scope.rs` | module-level values (M10): `const`s, enums and static fields, evaluated once at startup in Node's load order |
| `di.rs`, `realm.rs` | Nest's DI container; the realm lock |
| `js/` | JavaScript values, promises and the microtask queue, `console.log` (`util.inspect`), `JSON`, timers, `randomUUID()` |
| `serializer.rs` | `ClassSerializerInterceptor` (class-transformer's `instanceToPlain`) |
| `middleware.rs`, `packages/` | Express's layer stack after the routes (since M15 also the application's `app.use()` middleware before them); the supported packages (since M11 jsonwebtoken's HMAC port and passport's strategies, reached through `packages::call`; since M15 cookie-parser) |
| `signal.rs` | `app.enableShutdownHooks()` |
| `io.rs` | (M13, since 0.7.0) the process's one tokio runtime, shared with the server, and the I/O translated code waits for outside the realm |
| `pg/` | (M13, since 0.7.0) a Postgres client that behaves like node-pg 8.23.1: its protocol choice, SCRAM-SHA-256 and MD5, pg-pool, pg-types' parsers and `prepareValue`; `packages/typeorm/` builds TypeORM's statements on it |
| `packages/prisma/` | (M14, since 0.8.0) Prisma 7.10.1's client around Prisma's own query compiler crate: query serialization and parameterization, the plan interpreter, adapter-pg on the `pg/` client, interactive transactions; behind the runtime's `prisma` cargo feature, which the engine always has and a `--native` build only for an app that calls Prisma |

### Why JavaScript semantics live in the runtime

A handler's result becomes the response body through JavaScript itself: Nest sends `res.json(body)` for objects and `res.send(String(body))` for everything else. The exact bytes depend on number formatting (`1e21` is `1e+21`), object key order (integer-like keys first) and UTF-16 strings. These rules are re-implemented, which is exactly where mismatches could hide, so `tests/js_semantics.rs` runs the same inputs through a real Node.js process and compares, on thousands of generated values.

## Dependency injection

The container does what `NestFactory.create()` does:

1. **Scan.** The modules reachable from the root, depth first, imports in array order, every module once.
2. **Resolve.** Every provider and controller gets its constructor arguments by token, with `Injector.lookupComponent`'s rules.
3. **Instantiate.** Dependencies first, then `onModuleInit` and `onApplicationBootstrap` in Nest's order.

The generated code only removes boilerplate: tokens, visibility, instance identity and order are decided in the container. That leaves room for what comes later (request scopes, `ModuleRef.get()`), which all extend a runtime container. The translator links the runtime and runs the same `Graph::plan` at build time, so a wiring error becomes `NU0009` with Nest's exact message, and a graph that passed the build also passes at startup.

## Concurrency, promises and the realm lock

Since M3 an `await` is a real suspension. Promises follow the ECMAScript job order on a microtask queue: three async calls in `Promise.all` interleave at each `await` as in Node, a read-await-write in two of them loses an update exactly as in Node, and `return promise` settles two jobs later than `return await promise`.

Node runs each event-loop callback and then drains the microtask queue before it runs the next callback. The **realm lock** is held for one such callback: the dispatcher takes it, calls the handler, runs the microtask queue until it is empty and serializes the reply. Requests on different connections never interleave, as in Node. HTTP parsing, body parsing, routing and writing the response still run in parallel on the tokio runtime.

The real waits are a timer (`await new Promise(resolve => setTimeout(resolve, ms))`) and, since 0.7.0 (M13), a database query. A handler waiting for either does not hold the lock, so other requests run meanwhile, as on Node's event loop: a query's network part runs on the tokio runtime without the realm, and its reply comes back as one event-loop callback that takes the realm, settles the promise and drains the microtask queue.

## Swagger setup

Since 0.10.0 (M16). What `SwaggerModule.setup()` serves (the OpenAPI document, its JSON and YAML, Swagger UI's pages, `swagger-ui-init.js` and swagger-ui-dist's files) depends on the application's code, not on a request. So the **build computes it** with the installed `@nestjs/swagger`, and the binary serves the answers:

1. The application is emitted as `nest build` emits it with the tsc builder (its own TypeScript, `@nestjs/swagger`'s compiler plugin with its options); the emit equals real `nest build`'s on `11-swagger` and e-invoice-eu.
2. A Node process loads it and calls `NestFactory.create(AppModule, { preview: true })`: Nest scans the modules but creates no provider and runs no hook. It replays the global prefix, runs the application's own `DocumentBuilder` chain, `createDocument()` and `setup()` with the arguments the build read (constants), and records what `setup()` registered on Express: its routes and what each answers, the guard for swagger-ui-dist's stock files (12.1.2 refuses every method there, 12.1.3 only `GET` and `HEAD`: observed, not looked up) and the static mount.
3. The run is made **twice**, and the build refuses when the two differ (a `Date` or `Math.random()` in a decorator): the binary would serve one run's answer forever.
4. swagger-ui-dist's files go into the program as **one zstd frame**, decompressed on the first request by a pure-Rust decoder and served through the runtime's port of `send` (`ETag`, `Last-Modified`, 304, 206, 416, `HEAD`). In engine mode the frame follows the program's JSON in the payload; with `--native` it is compiled in.

A build of such an application therefore runs the application's module code on the build machine, as starting it would (an accepted cost of an exact document). The double run catches what differs between runs, not what differs between the build machine and the server: that is why only constants reach the build-time run, and why the document is frozen ([known differences](./compatibility#behavior-that-is-not-reproduced)). The cost: `hello-world` with one `setup()` is 1,756,240 bytes larger in engine mode and 2,055,744 bytes larger with `--native` (swagger-ui-dist 5.35.0: 12,467,151 bytes in 32 files, a 1,699,148-byte frame; at `8b6ce48`, Apple M5).

::: info Rejected designs
**Porting the generator to Rust**: `@nestjs/swagger`'s explorer and schema factory are about 5,600 lines, and 37 files changed between 12.1.2 and 12.1.3 alone; a port would follow every release, where the build-time run gets each release, the floor included, for free. **Computing the document from the frontend's own reading of the decorators**: a second implementation of the plugin's metadata and the scanner's rules. **Serving the compressed bytes with `Content-Encoding`**: `send` always answers with the identity bytes, so headers and body would differ from Node's. **Dropping the `.map` files**: they are 7.4 of the 12.2 MB (1.15 MB of the frame), but Node serves them, and the binary would answer 404. **Embedding the files uncompressed**: about 12.5 MB per application.
:::

## File types from the bytes

Since 0.11.0 (M16b). `FileTypeValidator` without `skipMagicNumbersValidation` asks the npm package file-type what an upload is, from its bytes, and Nest reads only the answer's `mime`. Unlike Swagger setup, the input exists only at request time, so the **runtime ports the function**: file-type 22.3.0's `fileTypeFromBuffer()`, statement by statement and in its order (about 2,700 lines of Rust), with the quirks that decide answers. Each pass compares against a zero-filled sample of 4,100 bytes, so a check past the end of the file compares with 0; a UTF-8 BOM or an ID3 tag restarts detection after it; ZIP, TIFF and ISO 9660 are read past the sample, so the whole file counts. gzip is the constant `application/gzip`, which is all Nest can see of it. The two ZIP entries file-type inflates go through the `miniz_oxide` crate, and their text through the runtime's own `TextDecoder`, `trim()` and `toLowerCase()`.

The port is compared with file-type in Node on 92,543 inputs (every signature taken from the source's syntax tree with its truncations, byte flips and tails, generators per format, random bytes, real files) and the inflater on 150,000 deflate streams, with no difference under Node 26 and 22. It adds 66,736 bytes to the engine. file-type is accepted only at 22.3.0, the version every supported `@nestjs/common` pins ([why](./packages#version-policy)).

::: info Rejected designs
**Detecting on the first 4,100 bytes**: wrong for ZIP, TIFF, ID3, PNG, EBML, ASF and ISO 9660, which read past them. **The Rust crates `infer` or `tree_magic`**: other signatures in another order, so other answers. **A table computed at build**: the detector is code, and its input arrives with the request. **file-type in an embedded JavaScript runtime**: about 100 MB more for one function, against the goal of everything in Rust. **Refusing ZIP or PNG with a 500**: every docx, xlsx or PNG upload would differ from Nest.
:::

## Scheduled jobs and time zones

Since 0.12.0 (M17). `@nestjs/schedule` runs a `@Cron()` job on cron 4.4.0, which computes the next fire instant with luxon 3.7 and the time zones of Node's ICU, and arms one `setTimeout` to it, again after each tick. The **runtime ports the three**: cron's parser with its error messages and its search for the next instant, done as cron does it, field by field on the start's wall-clock time, then read back in the job's zone with luxon's rule for the times a DST change skips or repeats (luxon guesses with the zone's offset *now*, so chained instants around a fall-back can even go backward in Node, and do here); the zones' offsets from the IANA database that jiff-tzdb bundles, pinned to the release Node's ICU has (2026e), never the machine's zoneinfo; and cron's `CronJob` and Nest's explorer and orchestrator, on callback timers that follow Node's timer rules. The build asks the application's own cron, at build, what Node would ask when it mounts each job, so an expression or zone cron rejects is a located diagnostic quoting cron's message. M17b (released in 0.14.0) adds the jobs an application makes at run time: its own `CronJob` and `CronTime` objects, the luxon `DateTime`s they return (six methods, with luxon's ISO text), and cron 4.4.1 and 4.4.2 next to 4.4.0, as two switches the build reads from each job's cron copy; their `onTick` is an arrow function the timer runs later on a copy of the variables it reads, the same machinery as Node's [timer globals](./features#timers).

The port is compared with cron and luxon in Node on 158,060 generated cases (every DST change of 2015 to 2036 in 23 zones, with 30-minute, 45-minute, two-hour, negative and midnight changes) and every bundled zone's offsets at each of its transitions of 1970 to 2100, with no difference under Node 26 and 22. The timed behaviour itself is compared by starting real Nest and the binary at the same wall-clock instant and comparing the lines their jobs write ([Verification](./verification#scheduled-jobs)). The engine carries it (569,072 bytes with the throttler, about 207 KB of them the tz data); a `--native` build compiles it only for an app that schedules jobs.

::: info Rejected designs
**A clock the binary can be told to fake**, to test DST in the difftest: a test-only path in the product; the pure functions are compared with Node instead. **The machine's zoneinfo**: another tz release than Node's ICU on most machines. **cron's JavaScript in an embedded engine**: against the goal of everything in Rust, for about 1,800 lines of port. **Jobs made at run time** in M17: they needed cron's and luxon's objects as application values, and came with M17b. **Variables shared between a callback and its function** (M17b), exact JavaScript but a new frame model for every closure: the callback gets a copy instead, and the forms a copy would answer differently are refused. **All of luxon** for its `DateTime`s: cron's results need six methods; luxon's own functions stay refused.
:::

## Why Rust? {#why-rust}

Where a binary can differ from Nest on Node, and where it does not. The numbers are from [the 2026-12-13 benchmark](./benchmarks#history-the-2026-12-13-run-without-a-database) (apps without a database); [the current one](./benchmarks#results) measures apps on PostgreSQL.

- **Startup.** Nest on Node loads and compiles its modules and `node_modules`, scans the module graph, reads decorator metadata and resolves providers before it listens. The binary loads no modules and reads no decorators: the graph is data (or, with `--native`, generated code), which the runtime container resolves again on every start, before it creates the instances, runs the lifecycle hooks and opens the socket. Measured from spawn to the first good response: 6.0 to 6.9 ms native, 8.3 to 9.4 ms engine, 160 to 194 ms Node.
- **Memory.** No V8 heap, no loaded `node_modules` and no JIT: idle RSS 3.0 to 3.3 MiB native, 6.5 to 7.1 MiB engine, 99 to 107 MiB Node. Values that handler code touches are still dynamic JavaScript values (`Value` in the runtime), so an app whose own data dominates memory gains less.
- **One artifact.** The output is a single executable, about 2.8 MB in engine mode and 1.4 to 1.7 MB with `--native` on macOS arm64 (the 10 difftest apps there were before M9: 2,776,288 to 2,826,448 bytes, the engine alone 2,788,672; 1,410,592 bytes for `hello-world` to 1,677,536 for `pipeline` with `--native`; `stat -f%z` of `dist/app` on an Apple M5, 2026-12-14), with no Node.js or `node_modules` needed at run time. An engine-mode binary is larger because the engine is built before any app exists: it carries the whole runtime and every supported package, where a native build links only what the app's code reaches. The engine has grown with the packages since: 4,771,552 bytes in 0.7.0, and 12,093,904 bytes with M14's final code, which links Prisma's query compiler into it (clean `cargo build --release --locked -p nest-ultrafast-engine` on an Apple M5, at `9bd2716`). An engine-mode binary is the engine plus the app's program, so it grew by the same 7.3 MB; a `--native` build links Prisma's crates only into an app that calls Prisma. M16b's file-type detector, with its ZIP reader and the `miniz_oxide` inflater, added 66,736 bytes: 12,922,672 before it was linked (`462cbb8`), 12,989,408 at `6102550` (the same command, Apple M5). M17's @nestjs/schedule and @nestjs/throttler, cron's port and the bundled tz database added 569,072 bytes: 12,989,440 at `fa56d18`, 13,558,512 at `8edcd0e`. M18's older Nest releases (the switches, their Logger, 404 and exception paths, content-type 1.0.5's port) added 67,600: 13,558,496 for 0.12.0 (`b5f812d`), 13,626,096 at `40bf871` (`cargo build --release --locked -p nest-ultrafast-engine` into an empty target directory, Apple M5).
- **Where it does not help (yet).** Handler code runs under the realm lock, one request at a time as on Node, so there is no multi-core parallelism for application code: in the benchmark the binaries used at most 2.6 cores of 10. Every JavaScript operation goes through the runtime's dynamic `Value` type, and in engine mode through the VM; a hot loop is not expected to beat V8's JIT. On the benchmark app with three guards and three interceptors per request, the binaries serve no more requests per second than Node.

## Packages

Most corpus apps that do not build are blocked by a package rather than by Nest's core. M5 adds the layer those packages go into: each supported package, identified by its import specifier, has **one module in each half** (frontend, translator, runtime) behind a registry, and the core never names a package. In engine mode the translator's module writes what the package contributes as LIR data, and the engine, which links every supported package, has a module of the same specifier that turns that data into the runtime's objects; the native backend prints Rust from the same data. See [Packages](./packages).

::: info Rejected designs
**Special cases in the core** (`if (name === 'ServeStaticModule')`) would spread every package over every core file. **Translating the package's JavaScript** reaches `fs`, streams and Express internals, far outside the translated subset. **Embedding a JavaScript engine** would lose the point of the project: no JavaScript at run time.
:::

The full design notes, with every rule and its source, are in [docs/architecture.md](https://github.com/junjuny0227/nest-ultrafast/blob/main/docs/architecture.md).
