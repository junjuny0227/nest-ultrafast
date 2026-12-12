# Differential testing

The difftest is the definition of "matches real NestJS". It builds an unchanged NestJS
app twice: once as the real Node.js application (the **oracle**) and once with
`nest-ultrafast build` (the **candidate**). Then it sends both the same requests and
compares the responses.

```sh
npm run difftest                    # every app that has a cases file
node difftest/run.mjs hello-world   # one app
```

Prerequisite: `npm install` at the repository root. The apps under `difftest/apps/*` are
npm workspaces, so this installs their pinned NestJS packages too.

## What `difftest/run.mjs` does

The steps below run in `difftest/run.mjs` and `difftest/lib.mjs`.

For each app (every `difftest/cases/<app>.json`, sorted, or the names given on the command
line):

1. **Oracle build.** Runs the app's own TypeScript compiler,
   `node <typescript>/bin/tsc -p tsconfig.build.json`, in `difftest/apps/<app>`. This
   writes `dist/main.js`.
2. **Candidate build.** Runs
   `cargo run -q -p nest-ultrafast-cli -- build --app difftest/apps/<app>` from the repo
   root. This is a release build and writes `dist/app`. If either build fails, the
   runner stops with exit code 2.
3. **Start both.** Picks two free ports and starts `node dist/main.js` and
   `dist/app`, each with `PORT=<port>` and `NO_COLOR=1` in the environment. A server is
   ready when a TCP connection to `127.0.0.1:<port>` succeeds. The runner waits up to
   30 s. It prints the time from spawn to first accept for each server. That number is
   a single sample, not a benchmark.
4. **Requests.** Sends each case to both servers with `node:http`. Each case has
   `method`, `path` (the raw request target, query string included), optional `headers`
   and optional `body`. Requests use `agent: false`, so each one opens a new connection.
   A case with `"concurrent": n` is sent n times at once, each copy on its own
   connection; the n responses are sorted by body and compared as one (statuses,
   header values and bodies joined), because the order in which concurrent requests
   finish is not part of the behavior, but what each of them answered is.
5. **Compare** status, headers and body (see below). Prints `ok` or `FAIL` with every
   difference.
6. Stops both servers and prints `<matched>/<total> matched`.

The process exits with 0 if every case of every app matched, 1 if any case differed, and
2 if a build or server start failed.

## Normalization

Only these normalizations are applied. Nothing else is normalized.

- **Header names** are lower-cased. Header **order** is ignored: headers are compared
  as a map from name to value.
- A **repeated header** is joined into one value with `", "`, in the order received.
- These headers are **dropped** on both sides:
  - `date`: it depends on the time.
  - `connection` and `keep-alive`: hop-by-hop headers, not part of the application's
    response.
- **Status codes** must be equal.
- **Header values** must be equal as strings. This includes `x-powered-by`,
  `content-type`, `content-length` and `etag`. A header present on one side and absent
  on the other is a difference.
- **Bodies** must be equal byte for byte (`Buffer.equals`).

## Current result

Against NestJS 12.6.3 / `@nestjs/platform-express` on Express 5.3.0 / Node 26:

- `difftest/apps/hello-world`: **28/28 matched**. The cases cover text, JSON, async,
  unicode, number and boolean replies; HEAD; case-insensitive routing; the optional
  trailing slash; percent-encoded paths; duplicate routes (the first one wins); the
  default status for each method; Nest's 404 body with the raw query; wrong method;
  OPTIONS; and `If-None-Match` / `Cache-Control: no-cache` freshness.
- `difftest/apps/params` (M1): **104/104 matched**. The cases cover route parameters
  (percent-decoding, an encoded `/`, `+` kept, malformed escapes as Nest's 400 even for a
  route of another method, case-insensitive literals, trailing slash, empty segments,
  registration order against a literal route); `@Query` (repeated keys as arrays,
  integer-like keys first, `+`, empty keys and values, malformed escapes, a missing value
  as `undefined`); `ParseIntPipe`/`ParseFloatPipe`/`ParseBoolPipe` (negative, huge,
  decimal, hex, padded, repeated and missing input; the first failing parameter wins);
  `@Body` (JSON and urlencoded bodies, malformed JSON with V8's messages, strict mode,
  empty and whitespace-only bodies, other and missing content types, an unsupported
  charset, an unknown content encoding, Latin-1 forms, a body on a GET, lone surrogates
  as text and as JSON); `@Headers` (case-insensitive names, Node's rules for repeated
  headers, Latin-1 values); every kind of exception body (no message, a message, a
  description, an object, an array, options, `HttpException`, an empty message, a
  `TypeError` as a 500, `String()` of an object without a prototype); `@HttpCode` (201,
  202 via `HttpStatus`, 204, 205), `@Header` (topmost wins, overrides `X-Powered-By`,
  stays on a pipe's 400), `null`/`undefined` results, freshness on a custom status and
  on an empty body, and the handler-logic subset (`===`, `!==`, `&&`, `||`, `??`, `!`,
  `?:`, unary `-`, `+` on strings, numbers, arrays and objects, template literals,
  `JSON.stringify`, `.length` in UTF-16). See `difftest/cases/params.json`.
- `difftest/apps/di` (M2): **45/45 matched**. Five modules (a `CoreModule` re-exported
  by `SharedModule`, `CatsModule` exporting `CatsService`, `StatsModule` importing it,
  and `CounterService` listed in two modules), three controllers. The cases cover the
  order of `onModuleInit`/`onApplicationBootstrap` across modules (logged by a shared
  `LoggerService` and read back over HTTP); state across requests in an in-memory cats
  CRUD (POST then GET, PATCH mutating a stored object in place, DELETE reassigning the
  array through `filter`, ids that keep counting after failed creates, `push` onto a
  nested array); `ConflictException`, `BadRequestException` and `NotFoundException`
  thrown inside services; `ParseIntPipe` before the service; `find`, `findIndex`,
  `filter` and `map` with arrow functions capturing parameters; `await` and returned
  promises of async methods; a controller field counting requests; one instance per
  declaring module (two `CounterService`s); `let`, `+=`, `-=`, `++`, `*`, `/`, `%`
  (negative remainders, division by zero, `NaN`) and comparisons; object spread; and a
  `TypeError` as Nest's 500. See `difftest/cases/di.json`. The cases run in file order
  against one server per side, so each case sees the state the ones before it left.
- `difftest/apps/async` (M3a): **46/46 matched**. Async handlers and services returning
  strings, objects, `undefined` and `null`; `await` of values, of `Promise.resolve()`
  (also of a promise) and inside `?:` and template literals; sync handlers returning
  promises; `Promise.all` over mixed values, `[]` and `array.map` of async calls; chains
  of async methods returning each other's promises; three async calls interleaving at
  each `await` in Node's order; `return promise` settling two jobs after
  `return await`; a lost update inside one request (`Promise.all` of read-await-write
  calls) and none across requests (sequential and 40 concurrent `POST`s); a rejection
  inside `Promise.all` as the exception reply, with the other call still running before
  the next request; `HttpException` 418, `BadRequestException` thrown before the first
  `await`, `NotFoundException` after one, a `TypeError` after an `await` as a 500;
  `@HttpCode`, `@Header` (kept on a rejection), 204, HEAD, `If-None-Match` and
  `ParseIntPipe` on async routes; async `onModuleInit` hooks of one hierarchy level
  interleaving as in Nest's `Promise.all`; and handlers calling `console.log` and
  `console.error`. See `difftest/cases/async.json`. stdout is not compared; a one-off
  run of the `log` and `create` cases gave byte-identical `console.log` lines (Nest's
  own logger lines aside), and `tests/js_semantics.rs` compares the formatting with Node
  on generated values.
- `difftest/apps/pipeline` (M3b): **59/59 matched**. Guards, interceptors and pipes at
  every level: a global `ValidationPipe`, a global guard instance and interceptor
  instance (`useGlobal*`), an async `APP_GUARD` reading `@Public()` metadata and an
  `APP_INTERCEPTOR` from a `CoreModule`, a controller `RolesGuard` with
  `Reflector.createDecorator()` roles and `getAllAndOverride`, a controller interceptor
  with `getAllAndMerge` of `SetMetadata` helpers, method guards, an async interceptor,
  an interceptor that throws before `next.handle()` or inside `map`, a class pipe with a
  dependency in `@UsePipes`, parameter pipe instances and the app's own `ParseIntPipe`.
  A trace service records what ran, and the cases read it back, so the order (guards,
  then interceptors before, pipes in parameter order, the handler, interceptors after,
  innermost first) is compared with Nest, not just the responses. `ValidationPipe` cases
  cover every rule's message and their order, wrong types, empty, array, string and
  missing bodies, `null` optional fields, `Length` counting a surrogate pair as one character (validator.js),
  `whitelist`, `forbidNonWhitelisted` (with the global pipe failing first),
  `disableErrorMessages`, `transform` of primitive parameters, a query DTO, and
  `__proto__`/`constructor` keys. Denials cover the 403 body, an `UnauthorizedException`
  thrown by a guard, and `@Header` kept or dropped as in Nest. See
  `difftest/cases/pipeline.json`. The `console.log` of the logging interceptor goes to
  stdout, which is not compared.
- `difftest/apps/providers` (M4): **43/43 matched**. Every custom provider kind under
  every token kind: a `useValue` object under a string token, shared by reference (a
  write through one injection is seen by all, including an `@Inject()` property alias),
  `useFactory` with `inject` over a string and an optional missing token, an `async`
  factory, a factory under a `Symbol()` token, `useClass` of another class than the
  parameter's type (calls go through the token to `LoudLogger`, whose missing `warn`
  gives V8's `TypeError` and a 500), `useExisting` of a class and of a string token,
  `@Optional()` parameters and properties with and without a provider, a `@Global()`
  `CoreModule` and a global dynamic `FlagsModule.forRoot(...)` used without imports, and
  `CounterModule.register(...)` imported twice with different options, each with its own
  `CounterService` and its own `useFactory` label. The lifecycle hook log checks Nest's
  order: global modules first, then dynamic modules by distance. See
  `difftest/cases/providers.json`.

`node difftest/wiring.mjs` checks the other half of M2: for each app in
`crates/nest-ultrafast-cli/tests/fixtures/wiring`, real Nest refuses to start and
`nest-ultrafast build` refuses to build, with the same message. **14/14 matched**
(missing provider, not exported, interface-typed dependency, provider cycle, module
cycle, unknown export, provider in `imports`, class used before its declaration; since
M4 an unknown string token, a token a dynamic module does not export, a factory's
unknown symbol, an unknown exported token, an unknown `@Inject()` property and an alias
of an unknown token).

**Negative controls.** To check that the runner can actually fail, route matching in
the runtime was temporarily made case-sensitive (hello-world), and the `ParseIntPipe`
message was temporarily changed (params: 95/104, every pipe case failed). For `di`,
the container's module order for lifecycle hooks was temporarily reversed (43/45: both
cases that read the hook log failed). For `async`, `await` of an already settled
promise was temporarily made to continue at once instead of in a microtask (41/46:
the hook order, the interleaving, the return-versus-await order, the lost update and
the log after a rejection failed). For `pipeline`, the interceptor chain was temporarily
nested in reverse (54/59: both envelope orders, the async interceptor's wrapping and two
trace reads failed), and class-validator's rule order per property was temporarily
reversed (51/59: every multi-message 400 failed). All changes were reverted afterwards.

## Shared code and the corpus

The start, request and comparison logic lives in `difftest/lib.mjs`
(`buildOracle`, `runCases`, `compare`). `difftest/run.mjs` and the corpus runner
`corpus/run.mjs` both use it, so a corpus app is compared by exactly the rules above.
`runCases` has one extra mode for the corpus: with a fixed `port` (nestjs/nest samples
mostly call `app.listen(3000)` and ignore `PORT`), the oracle runs alone on that port and
answers every case, then the candidate does, and the responses are compared afterwards.
The difftest apps keep the default mode, both servers at once on free ports. See
[corpus/README.md](../corpus/README.md) for the corpus.

## CI

`.github/workflows/ci.yml` runs on every push to `main` and every pull request, on
`ubuntu-latest` with stable Rust and Node.js 22 (the `engines` minimum in
`package.json`):

1. `npm ci`
2. `cargo fmt --all -- --check`
3. `cargo clippy --workspace --all-targets --locked -- -D warnings`
4. `cargo test --workspace --locked`
5. `node difftest/run.mjs`: real NestJS against nest-ultrafast; any mismatch exits 1 and
   fails the job.
6. `node difftest/wiring.mjs`

A `corpus` job is the corpus parity guard: it deletes the committed `results.json`, runs
`node corpus/run.mjs --app 01-cats-app` (the sparse nestjs/nest checkout and the
sample's `node_modules` are cached by `apps.toml`'s hash) and fails unless the fresh
result is `matches` with every case matched.

A third job runs `cargo check --workspace --all-targets --locked` on Rust 1.88, the
`rust-version` in `Cargo.toml`. Cargo's target directories, including the generated
projects of the difftest apps (`difftest/apps/*/.nest-ultrafast/target`), are cached.

The full corpus is run by hand and its results are committed; CI runs only
`01-cats-app`, as a guard. Locally, the difftest and the wiring check also matched on
Node.js 22.22 at M3a (8/8, 28/28, 104/104, 45/45, 46/46), and `cargo check` passes on
Rust 1.88.

## Adding cases

Append objects to `difftest/cases/<app>.json`:

```json
{ "name": "matching If-None-Match is 304", "method": "GET", "path": "/",
  "headers": { "If-None-Match": "W/\"c-Lve95gjOVATpfV8EL5X4nxwjKHE\"" } }
```

| Field     | Required | Meaning                                                |
| --------- | -------- | ------------------------------------------------------ |
| `name`    | yes      | Shown in the output                                    |
| `method`  | yes      | HTTP method, sent as is                                |
| `path`    | yes      | Raw request target, sent without re-encoding           |
| `headers` | no       | Request headers (an array value sends the header twice) |
| `body`    | no       | Request body string                                    |
| `concurrent` | no    | Send n copies at once, each on its own connection, and compare them as a multiset |

A case does not state the expected response. The oracle produces it on every run.

Node's client sends a body on `GET` without a `Content-Length`, which Node's server then
rejects before Nest sees it. Give such a case an explicit `Content-Length` header.

## Adding an app

1. Create `difftest/apps/<app>/` as an ordinary Nest app, with `package.json`,
   `tsconfig.json`, `tsconfig.build.json`, `nest-cli.json` and `src/main.ts`. Pin the
   `@nestjs/*` and `typescript` versions as `hello-world` does. Do not add anything for
   nest-ultrafast: the point is that the app is unchanged.
2. The app must read its port as `app.listen(process.env.PORT ?? <n>)` (or `||`), because
   the runner assigns ports through `PORT`.
3. Run `npm install` at the root. The app becomes an npm workspace through the
   `difftest/apps/*` glob.
4. Add `difftest/cases/<app>.json`. The runner picks up every cases file. A cases file
   without a matching app directory makes the run fail.
