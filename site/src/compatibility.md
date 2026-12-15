---
title: Known differences
description: What nest-ultrafast knowingly does not reproduce, the requests it answers with a 500, and the versions its behavior was compared against.
---

# Known differences

nest-ultrafast fails the build for source code it cannot translate exactly. Some differences are not visible in the source, though. They are listed here so that no difference is silent.

## What the behavior is compared against

The [difftest](./verification) compares with **NestJS 12.6.3** on `@nestjs/platform-express` with **Express 5.3.0** and **Node 26**, and the whole difftest of 0.2.1 also matched on NestJS 12.6.2 (656/656 cases in both build modes; macOS arm64, Apple M5, Node 26.13.0), the version every corpus sample pins. `ValidationPipe` is reproduced over class-validator 0.15.1 and class-transformer 0.5.1. The default app of `nest new` was checked as `@nestjs/cli` 12.0.15 scaffolds it, and a CI workflow checks a fresh one with the newest 12.x on every push and daily.

Since 0.2.1, the build checks Nest core where the app calls `NestFactory.create()`, the same way it checks a [supported package](./packages#version-policy): each accepts the tested version up to the next major (for a 0.x package, the next minor).

| Checked | Range |
| --- | --- |
| `@nestjs/core`, `@nestjs/common`, `@nestjs/platform-express` | `>=12.6.2 <13.0.0` |
| `express` (loaded by `@nestjs/platform-express`) | `>=5.3.0 <6.0.0` |
| `rxjs` (observables in handlers and interceptors) | `>=7.8.2 <8.0.0` |
| `class-validator`, `class-transformer` (where `new ValidationPipe()` is) | `>=0.15.1 <0.16.0`, `>=0.5.1 <0.6.0` |
| `class-transformer` (where `ClassSerializerInterceptor` is) | `>=0.5.1 <0.6.0` |

Any other installed version, and any prerelease, fails the build with [`NU0010`](./diagnostics#nu0010). An app on NestJS 12.0 to 12.6.1, which 0.2.0 built, now fails: those versions were never tested. Express's own dependencies (qs, body-parser, router, path-to-regexp, ...) are not checked one by one; the [drift workflow](./verification#the-drift-workflow) installs the newest version inside every range, and whatever Express then resolves, every day, and runs the difftest in both modes.

Both build modes are compared: [engine mode](./how-it-works#engine-mode), the default, and the native build (`--native`) run the same lowered program on the same runtime and match real Nest on the same cases, in the difftest and in the corpus, and the differences below apply to both. What the lowering cannot express fails both with `NU0011`.

## Requests the binary answers with a 500

A few kinds of request need parsing that nest-ultrafast does not implement yet. The binary does not guess: it answers `500 {"statusCode":500,"message":"Internal server error"}` and writes the reason to stderr (`nest-ultrafast: answered POST /x with a 500: nest-ultrafast does not support ... yet`). Real Nest answers these normally.

- urlencoded bodies with bracket keys (`a[b]=c`, `a[]=1`), which `qs` turns into nested objects and arrays;
- request bodies with `Content-Encoding: gzip`, `deflate`, `br` or `zstd`;
- JSON bodies in a UTF-16 or UTF-32 (or UTF-7) charset;
- a JSON array body reaching a `ValidationPipe` with `whitelist` that no earlier `ValidationPipe` rejected, and a `ValidationPipe` on a parameter typed with a class from a package other than the JavaScript built-ins;
- a conditional request for a static file with a date that is neither an HTTP date nor ISO 8601 in UTC but has a digit in it (`send` reads it with V8's `Date.parse`, which accepts many more forms).

## Behavior that is not reproduced

- **Pipelined requests interleave in Node.** When an HTTP/1.1 client pipelines several requests on one connection and they arrive in one TCP read, Node starts all their handlers in the same event-loop callback, so their `await`s interleave. nest-ultrafast serves a connection's pipelined requests one after another. Requests on different connections never interleave in either. Browsers do not pipeline.
- **Guards, interceptors and pipes run under the realm lock.** Two requests' interceptors never interleave (in Node they could, around real I/O; there is none in the supported subset).
- **`ValidationPipe` is reproduced, not run.** Other versions of class-validator may word messages differently.
- **Provider creation order.** Nest starts loading all providers of a module at once and each waits for its dependencies; nest-ultrafast creates them one after another, each after its dependencies. The order is observable only through side effects of factories and, since M10, of constructor bodies and field initializers; `difftest/apps/module-scope` checks one module's five providers and three controllers, which match. Lifecycle hooks keep Nest's order.
- **Module-level code runs only where translated code reads it** (M10). Node runs every top-level statement of every file it loads; nest-ultrafast evaluates the module-level values translated code reads (`const`s, `enum`s, static fields), in Node's order, before anything else. A top-level statement or an unread `const` with a side effect is not reproduced, and a module-level value that throws stops the start with the binary's own line and status 1.
- **Nested dynamic modules** are added level by level instead of concurrently, which is the same order for the shapes tested (one level).
- **`console.log` column widths.** When `util.inspect` lines up an array of more than six items in columns, a rarer wide or zero-width character can pad a column differently.
- **Shutdown: signals on Unix only.** `app.enableShutdownHooks()` listens for signals with `signal(2)` on Unix; elsewhere the binary does not listen for them. A shutdown hook that throws is logged as `nest-ultrafast: X.onModuleDestroy() threw ...` instead of Nest's `Logger.error` with a stack.
- **`ClassSerializerInterceptor` is reproduced, not run**, for the decorators the build accepts.
- **`@nestjs/serve-static` is reproduced, not run.** A file is read whole and sent with a `Content-Length`, as `send` sends it, but not streamed: a file that changes while it is sent, or a read error after the first bytes, ends differently.
- **Nest's logger lines are the binary's own.** The binary prints none of Nest's startup log (`[NestFactory]`, `[InstanceLoader]`, `[RoutesResolver]`, ..., including the lines for the modules Observe adds). The lines it does write for Nest's logger (an exception's error, Observe's notice, since 0.3.0 the application's own `Logger` lines in `main.ts`, and since M10 those of its providers' and controllers' `Logger` fields) go to stderr as `nest-ultrafast: LEVEL [Context] message`, without Nest's `[Nest] <pid> - <date>` prefix and without the stack; Nest writes `VERBOSE`, `DEBUG`, `LOG` and `WARN` to stdout. Which lines print and their text are Nest's: `difftest/observe.mjs`, `difftest/startup.mjs` and `difftest/logs.mjs` compare them with Nest's. A `{ timestamp: true }` logger's ` +<ms>ms` is there exactly when Nest's is; its number is the binary's own timing.
- **A start that fails while `NestFactory.create()` creates the instances, with a `.catch()` handler** (since 0.3.0, not difftested). Under Nest's default `abortOnError: true`, a constructor or factory that throws there makes Nest log the error and exit with status 1 without running the handler; the binary runs the handler and exits with its status. Starts that fail later (a lifecycle hook, the port, the host, the statements after `listen()`) are the same in both and difftested.
- **What a failed start writes besides the application's lines** (since 0.3.0). The binary writes its own lines on stderr: `nest-ultrafast: listening on port <n>` when it listens, and a line saying why a start failed (`nest-ultrafast: Address already in use (os error 48)`). Node writes nothing of its own when a `.catch()` handler handles the rejection, and without a handler it prints the error with its stack. The `.catch()` handler's `console` and `Logger` lines are the same in both: `difftest/startup.mjs` compares stdout, stderr and the logger lines of every failed start, without the binary's own `nest-ultrafast:` lines and Node's report of the unhandled rejection.
- **A port from configuration that is no number.** `app.listen()` with a string from `ConfigService` that is not a number makes Node listen on a Unix socket or named pipe of that name; the binary refuses to start, with a message saying so.
- **`Logger` arguments typed `any`.** An object passed to a `Logger` line in the bootstrap is a build diagnostic when its type says so; one typed `any` that turns out to be an object at run time fails the start with the runtime's error that it is not supported. In method bodies (M10) an argument typed `any` or `unknown` is a build diagnostic.
- **`@nestjs/observe` is reproduced unconnected only.** Its in-process spans are not reproduced, since nothing reads them unconnected. A `traceparent` from Observe's browser SDK gets a random UUIDv7 as the trace id, where Observe would reuse the SDK's (only in log lines). One key set in the environment and not the other stops the binary at startup, where Observe would warn and send nothing.
- **`@nestjs/config` reads its env files before the application's code runs.** Node reads them while the file that calls `ConfigModule.forRoot()` loads, after the files it imports: code that runs when an earlier file loads would not see the files' variables in Node and sees them in the binary. Factories, `app.listen(process.env.PORT)` and handlers see the same `process.env` in both. The binary's `process.env` is its own view and is never written to the operating system's environment.
- **`@nestjs/config`'s configuration is merged as each `ConfigService` is created.** Nest makes the `ConfigService` of `forFeature()` and of `ConfigModule` imported by itself wait for `forRoot()`'s `load` factories; the binary merges each module's factories when that module's `ConfigService` is created. A constructor or factory that reads another module's configuration during startup can see it missing; handlers and lifecycle hooks always see all of it.

::: info
Nest's own logger lines (`[Nest] ... LOG`) are not compared by the difftest's `run.mjs`; stdout is compared only for cases that ask for it (`"stdout": true`), and stderr never. `difftest/observe.mjs` compares the lines `@nestjs/observe` adds.
:::

Since 0.4.0 (M10):

- **The text of a `TypeError` V8 composes from the source.** Destructuring `null` or `undefined`, or iterating a value that is not iterable, answers the same 500 as Nest; the `ExceptionsHandler` line carries V8's message, which names the expression as V8 prints it. nest-ultrafast prints names, `this`, property chains, calls and `await` as V8 does; for other expressions its text can differ.
- **An error that is no `HttpException`: the 500 is Nest's, the log line has no stack.** Nest logs `ERROR [ExceptionsHandler] Error: boom` and then V8's stack frames, paths and line numbers of the compiled JavaScript that a binary does not have; the binary writes the first part and no frames. `difftest/logs.mjs` masks exactly those frames.
- **A handler with `@Res()` that does not send.** Node leaves the request open until the client or a timeout gives up; the binary answers a 500 and logs why.
- **The response of `@Res()` goes out when the handler settles.** Node writes it at the `res.json()` call; only the timing differs. A header set or a second response sent afterwards makes Node throw `ERR_HTTP_HEADERS_SENT`, which Nest only logs; the client gets the first response in both, and the binary's log line is its own.
- **Header values and request targets outside printable ASCII.** A header value a handler sets with other characters, and `req.path` of a request target Express reads with Node's legacy `url.parse()`, answer a logged 500. A `redirect('')` writes no `express deprecated` warning.

Since M11 (on `main`, not released yet):

- **A caught error printed by the application has no stack frames either.** `this.logger.error('failed', e)`, `this.logger.error(msg, e.stack)` and `console.error(e)` write what Node writes up to V8's frames: the stack's first lines (`Error: boom`, `TokenExpiredError: jwt expired`) and then, as `util.inspect` lists them, the error's own properties (an `HttpException`'s `response`, `status`, `options`; jsonwebtoken's `expiredAt`). Node writes the frames between the two; the binary does not, and writes the ` {` that opens the properties at the end of the first part. `difftest/logs.mjs` masks only the frames. A `console` format string with `%` that prints a caught error is refused (500 and a log line).
- **A failed start's `ExceptionHandler` entry has no frames.** When a constructor throws while Nest creates the instances (passport-jwt's `JwtStrategy requires a secret or key`), both exit with status 1; Nest logs the error with its stack, the binary writes its own line (`nest-ultrafast: creating JwtStrategy threw TypeError: JwtStrategy requires a secret or key`). `difftest/startup.mjs` leaves those frames out.
- **Reading the text of an error the runtime does not reproduce is refused.** A caught error's `message`, `String(e)`, `e.stack`, or printing it, is Node's text for an `HttpException`, an error of the application and the errors of ported packages. For an error whose text V8 composes (a `TypeError` of a property read of `undefined`, a stack overflow) the request answers `500 {"statusCode":500,"message":"Internal server error"}` and logs `nest-ultrafast: answered GET /x with a 500: nest-ultrafast does not support reading the text of a caught error whose text V8 (or a package nest-ultrafast does not port) composes; ...`, where Node would go on with V8's text. `instanceof` and `throw e` are unaffected. A caught string (eventemitter2's `emitAsync('error')` rejects with one) reads as itself but is not printed.
- **A built-in prototype's method read as a property is refused.** `payload.sub` (or `.at`, `.includes`, ...) on a plain object is its own property or `undefined`, as in V8; on a string (the payload of a JWT that is plain text), an array or a class instance without that property, V8 would answer the prototype's function, and the binary answers a logged 500 instead.
- **`JwtService` refuses keys it does not reproduce.** A PEM key or a `KeyObject` as the secret, `secretOrKeyProvider`, the deprecated `secretOrPrivateKey`, an `encoding` other than UTF-8, a truthy `clockTolerance` that is no number (when the token has an `nbf` or `exp`), and an algorithm written in another case (`hs256`, which jwa reads differently under jsonwebtoken 9.0.2 and 9.0.3) answer a logged 500 where Node would sign or verify. An `algorithms` verify option that is neither an array nor a string is a 500 in both, but the binary logs its own line instead of Node's `TypeError`. Everything else of jsonwebtoken 9 with HMAC secrets is reproduced.
- **An `@OnEvent` listener error whose text is V8's gets the binary's own log line.** `@nestjs/event-emitter` logs what a listener throws as `ERROR [Event] <message>` and the stack; the binary writes that line (without frames) for an `HttpException`, an error of the application and the errors of ported packages, and for an error whose text V8 composes writes its own line instead (`nest-ultrafast: the @OnEvent listener ... threw an error whose text nest-ultrafast does not reproduce ...`). The other listeners and the emitting code go on as in Node.
- **passport's own `session` strategy is refused.** `AuthGuard('session')` without an application strategy of that name answers a logged 500; an unknown name answers Node's 500 (`Unknown authentication strategy`).

## Not supported yet

Everything else that the build does not translate fails with a located diagnostic: see the [Overview](./overview/controllers) pages for each building block and [Diagnostics](./diagnostics) for every code. The biggest gaps today are the JavaScript standard library (methods of strings, arrays, `Map`/`Set`, `Date`), exception filters, middleware of the application (`app.use()`), request scopes, `forwardRef()`, the `main.ts` forms still diagnosed ([`NU0006`](./diagnostics#nu0006): `rawBody: true`, a logger object, `enableVersioning()`, `useStaticAssets()`, `.then()` on `bootstrap()`, other HTTP adapters), and every package other than the eight [supported packages](./packages).
