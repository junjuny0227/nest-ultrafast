# Differential testing

The difftest is the definition of "matches real NestJS". It builds an unchanged NestJS
app twice: once as the real Node.js application (the **oracle**) and once with
`nest-ultrafast build` (the **candidate**). Then it sends both the same requests and
compares the responses.

```sh
npm run difftest                     # every app that has a cases file, engine mode (the default build)
node difftest/run.mjs hello-world    # one app
node difftest/run.mjs --native       # the same, with the native build (build --native)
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
   root (cargo builds the CLI there; the app itself is built without cargo). This is an
   engine-mode build: the app's lowered program attached to the release engine, which
   the runner builds once before the first app (`cargo build -q --release -p
   nest-ultrafast-engine`). With `--native` the command is `build --native`, a release
   cargo build of the generated Rust. Either writes `dist/app`. If either build fails,
   the runner stops with exit code 2.
3. **Start both.** Picks two free ports and starts `node dist/main.js` and
   `dist/app`, both in the app's directory (`difftest/apps/<app>`, where
   `@nestjs/config` finds `.env`), each with this process's environment, the app's
   variables ([below](#variables-of-the-process)), `PORT=<port>` and `NO_COLOR=1`. A server is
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

### Variables of the process

An app may need variables that a deployment sets in the process's environment besides
its env files (M9, for `@nestjs/config`: which wins, an empty variable, `skipProcessEnv`).
`difftest/cases/<app>.env.json`, next to the cases file, holds them as one object of
strings; the runner adds them to both servers' environment, oracle and candidate alike:

```json
{
  "SHARED": "from-process",
  "EMPTY_IN_PROCESS": "",
  "CATS_LIMIT": "7",
  "DATABASE_SSL": "true"
}
```

(`difftest/cases/config.env.json`.) The file is optional; `config`, `config-override`,
`config-ignore`, `jwt` and `passport` have one, and since M12 `stdlib-date` (since M13 also
the six `orm-typeorm-*` apps, whose `date` and `timestamp` columns node-pg reads in local
time, and since M14 the four `orm-prisma-*` apps) has `{ "TZ": "UTC" }`: Node computes a `Date`'s local time in the zone `TZ` names, and the
binary reproduces local time only in UTC ([known differences](diagnostics.md#known-differences)),
so both servers run under `TZ=UTC` whatever the machine's zone. A file name ending in `.env.json` is never taken for an
app's cases. The app's env files themselves (`.env`, `.env.local`) live in its
directory, as in a real project, and both servers read them from there.

### A database

Since M13 an app may declare a Postgres database in `difftest/cases/<app>.db.json`
(`difftest/db.mjs`); the six `orm-typeorm-*` apps and, since M14, the four `orm-prisma-*`
apps do:

```json
{
  "seed": "db/seed.sql",
  "env": {
    "DATABASE_URL": "postgres://{user}:{password}@{host}:{port}/{database}"
  },
  "masks": ["note.createdAt", "note.updatedAt"]
}
```

(`difftest/cases/orm-typeorm-write.db.json`.)

- **One server per run.** On the first app that needs it, the runner starts one
  PostgreSQL 18.7 from npm `embedded-postgres` (`18.7.0-beta.19`, an exact root
  devDependency, so local runs and CI run the same binaries) in `target/difftest-postgres`:
  C locale, the server's `TimeZone` UTC, `fsync` off, `127.0.0.1` on a free port. It is
  stopped and its directory removed when the run ends; a stale `postmaster.pid` from an
  interrupted run is cleaned up first.
- **One copy per side.** Each app gets a template database with its `seed` SQL applied,
  and the oracle and the candidate each get a fresh copy of it (`CREATE DATABASE ...
  TEMPLATE ...`), so both start from the same rows and neither sees the other's writes.
  `env` is added to each server's environment with `{user}`, `{password}`, `{host}`,
  `{port}` and `{database}` naming that side's own copy behind its proxy.
- **A recording proxy per side** writes down every message the client sends, per
  connection in the order the connections were opened: the startup parameters, simple
  `Query`s, `Parse`/`Bind` (with the values; binary ones as hex)/`Describe`/`Execute`/
  `Sync`, `Close` and `Terminate`. The password exchange is written only as `auth`
  (SCRAM's nonces are random), and each side's database name as `{database}`.
- **Two more cases.** After the cases, with both servers stopped, the runner compares
  `[db] statement log` (the two sides' messages) and `[db] table dump` (every table of the
  `public` schema with its columns, types and defaults, its rows in the text format
  ordered by every column, and every sequence's last value). Both count as cases of the
  app: `orm-typeorm-basic`'s 25 cases are 27 checks.
- **Masks.** A timestamp column the server's clock fills (`DEFAULT now()`,
  `CURRENT_TIMESTAMP`, TypeORM's create and update dates) is listed in `masks`
  (`table.column`): in the dump its values within a day of the dump read `<now>`; other
  values are compared as they are. Responses that carry such a value mask it per case, as
  for any random value ([masks](#masks-for-random-values)). Nothing else is relaxed.
- **Identifiers the client generates** (M14). Prisma's `@default(cuid())` and `uuid()` are
  made by the client at random. `generated` (`{ "post.id": "cuid" }`) names text columns
  holding them: in the dump a value of exactly that format reads as its mask, a cuid as
  `<cuid NNNN HH>` with its per-process counter and the host part of its fingerprint
  kept, a version 4 UUID as `<uuid4>`, and a value of any other format stays as it is, so
  a wrong format is a difference. `logMasks` (`["cuid", "uuid", "now"]`) applies the same
  masks to the statement log (`now`: a `YYYY-MM-DD HH:MM:SS[.fff]` timestamp within a day
  of the check, the client's `now()` sent as a parameter). `orm-prisma-write` uses both.
- **Prisma's client** (M14). For an app with `prisma/schema.prisma`, `buildOracle()` first
  runs `prisma generate` (`generatePrisma` in `difftest/lib.mjs`; the schema only, no
  database or network), which writes the prisma-client-js client both the oracle and
  `nest-ultrafast build` read; `scripts/ci/drift.mjs` does the same before its check.
- **Sequential.** A database app's cases must not be `concurrent`: the order in which two
  connections' messages arrive is the server's and the network's, while sequential cases
  give a deterministic log per connection. Two harness runs must not run at once either
  (they share `target/difftest-postgres`).
- **CI.** Root `npm ci` installs the platform's `@embedded-postgres/*` package, so the CI
  jobs that run `difftest/run.mjs` in each mode run the database apps with nothing else
  set up. A file name ending in `.db.json` is never taken for an app's cases.

Why the log and the dump and not only the responses, and why not Docker or a CI service:
[architecture.md](architecture.md#nestjstypeorm-and-postgres-m13).

## Engine mode and native mode

The runner checks one build mode per run, and every app runs in both:

- **engine mode**, the default (`node difftest/run.mjs [apps]`): `nest-ultrafast build`,
  the program attached to the prebuilt engine
  ([architecture.md](architecture.md#engine-mode));
- **native mode** (`node difftest/run.mjs --native [apps]`): `nest-ultrafast build
  --native`, Rust printed from the same program and compiled by cargo.

The runner prints `engine mode: <apps>` or `native mode: <apps>` first. `--engine` is
accepted and changes nothing (engine mode was opt-in in M6, under that flag);
`--native --engine` is refused. Everything but the candidate build, the cases and the
comparison included, is the same in both modes.

Without app names, a run covers every app with a cases file, except those listed for
that mode in the `excluded` table at the top of `difftest/run.mjs`
(`{ engine: { app: reason }, native: { ... } }`); a full run prints
`skipped in <mode> mode: <app> (<reason>)` for each, and an app named on the command line
always runs. The table is empty: all 103 apps match in both modes (6625/6625 each, at
`1c5f27a`, M24), the ten of M7, `hello-world` (29/29), `params` (122/122), `di` (45/45),
`providers` (44/44), `async` (46/46), `pipeline` (117/117), `bootstrap` (56/56),
`serve-static` (60/60), `cache-manager` (60/60) and `event-emitter` (42/42), the five of
M9's first part, `nest-new` (18/18), `observe` (15/15), `config` (76/76),
`config-override` (10/10) and `config-ignore` (6/6), and the eight `main.ts` apps of
0.3.0, `bootstrap-forms` (12/12), `bootstrap-imported` (6/6), `cors-default` (16/16),
`cors-options` (19/19), `cors-continue` (16/16), `cors-fixed` (16/16),
`bootstrap-config` (7/7) and `bootstrap-logger` (4/4), and the seven of M10,
`params-custom` (88/88), `logger-providers` (10/10), `syntax` (68/68), `module-scope`
(31/31), `exceptions` (71/71), `req-res` (72/72) and `swagger` (35/35), and the three of
M11 (since 0.5.0), `jwt` (65/65), `passport` (121/121) and `caught-errors`
(71/71), and the five of M12 (since 0.6.0), `stdlib-strings` (252/252), `stdlib-date`
(317/317), `stdlib-collections` (387/387), `stdlib-arrays` (670/670) and `stdlib-node`
(909/909, 14 of them since M20), and the six of M13 (since 0.7.0), `orm-typeorm-basic` (27/27), `orm-typeorm-root`
(7/7), `orm-typeorm-read` (49/49), `orm-typeorm-write` (39/39), `orm-typeorm-migrate`
(6/6) and `orm-typeorm-qb` (50/50), and the four of M14 (since 0.8.0), `orm-prisma-read`
(43/43), `orm-prisma-relations` (62/62), `orm-prisma-write` (56/56) and `orm-prisma-tx`
(30/30), each count with its statement log and table dump, and the six of M15 (since 0.9.0),
`bootstrap-code` (14/14), `express-settings` (67/67), `express-defaults` (16/16),
`bootstrap-app-logger` (4/4), `bootstrap-app-logger-routes` (5/5) and `middleware`
(38/38), and the eleven of M16 (since 0.10.0), `zone-abort`, `zone-rethrow`,
`zone-abort-plain`, `zone-rethrow-plain` and `zone-load` (5/5 each), `swagger-setup`
(76/76), `sample-11-swagger` (22/22), `multer` (109/109), `sample-29-file-upload` (20/20),
`einvoice-nest` (28/28) and `sample-19-auth-jwt` (24/24), and the four of M17,
`throttler` (46/46), `throttler-named` (19/19), `throttler-guard` (16/16) and `schedule`
(17/17), and M18's `params-uuid` (9/9; M18 also added cases to `params`, `exceptions`,
`pipeline` and `providers`, and moved four from `params-custom`), and the three of M17b,
`timers` (9/9), `schedule-dynamic` (18/18) and `schedule-cron-442` (3/3), and the three of
M20 (0.16.0), `sse` (21/21), `sse-values` (10/10) and `sample-28-sse` (6/6), and the four of
M21 (0.17.0), `sample-35-zod-validation` (20/20),
`sample-36-valibot-serializer` (3/3), `standard-schema-zod` (54/54) and
`standard-schema-valibot` (22/22), and the four of M22 (0.17.0), `sample-15-mvc`
(9/9), `views` (31/31), `views-production` (7/7) and `views-extension` (11/11), and the
sixteen of M23 (0.18.0), `sample-10-fastify` (20/20), `sample-17-mvc-fastify` (15/15),
`fastify-edge` (299/299), `fastify-prefix` (29/29), `fastify-static` (445/445),
`fastify-views` (66/66), `fastify-views-production` (111/111), `fastify-packages` (59/59),
`fastify-typeorm` (31/31), `fastify-prisma` (30/30), `fastify-top-level` (6/6),
`bootstrap-top-level` (6/6), `uploaded-file` (63/63), `fastify-uploaded-file` (44/44),
`sse-middleware` (66/66) and `sse-cors` (73/73), and M24's `pipe-metadata` (51/51),
`builder-swc` and `builder-webpack` (26/26 each).
(`difftest/apps/bootstrap-quiet`
has no cases file: only `startup.mjs` runs it; nor have `sample-27-scheduling`,
`schedule-jobs` and `schedule-shutdown`, which only `schedule.mjs` runs, nor M19's
`sample-18-context`, `context` and `context-rethrow`, which only `startup.mjs` runs, nor M23's
`wire-express`, `wire-mounted` and `wire-fastify`, which only `wire.mjs` runs, and
`shutdown-answers`, which only `shutdown.mjs` runs, nor M24's apps with gateways, which only
`ws.mjs` and `io.mjs` run. M6 kept the list of engine-mode apps in
`difftest/engine.json`; M7 removed it.)

`node difftest/wiring.mjs`, `node difftest/shutdown.mjs`, `node difftest/observe.mjs`,
`node difftest/startup.mjs`, `node difftest/logs.mjs`, `node difftest/schedule.mjs`,
`node difftest/wire.mjs`, `node difftest/ws.mjs` and `node difftest/io.mjs` (below) take the same flags and match 16/16, 5/5, 6/6, 116/116, 15/15,
9/9, 1,229/1,229, 429/429 and 182/182 in both modes (at `1c5f27a`, M24; macOS arm64, Node.js 26.15.0). The wiring is checked before anything is lowered,
in both backends, so engine mode shows that an engine build stops with the same
`NU0009` instead of attaching a program; the engine's container itself reports a wiring
error with Nest's words too (a unit test of `crates/nest-ultrafast-engine/src/app.rs`).
`shutdown.mjs` builds the engine first in engine mode, like `run.mjs`.

**Negative controls** (M6, each reverted after the run): with the VM's RxJS `map`
running as `tap`, `pipeline` dropped to 37/59 (every case whose interceptor maps the
response); with entity getters returning `undefined`, `bootstrap` dropped to 46/56 (the
serializer and getter cases); with the engine's event-emitter package ignoring
`@OnEvent({ priority })`, `event-emitter` dropped to 23/30 (the listener-order cases).

## Normalization

Only these normalizations are applied. Nothing else is normalized, unless a case opts in
to a mask (below).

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
- **stdout**, for a case with `"stdout": true` only: what each server wrote to stdout
  from the moment the case's request was sent until its output had been quiet for
  100 ms (`console.log` in a handler or an event listener) must be equal as a string.
  Nest's own logger lines are written at startup, before any case, and its error lines
  go to stderr, which `run.mjs` never compares (`difftest/observe.mjs` compares the
  lines `@nestjs/observe` adds, [below](#observes-log-lines)). Cases without the flag
  ignore stdout.

### Masks for random values

A response that holds a value that differs on every run, such as the UUID of
`randomUUID()`, cannot be equal byte for byte. Such a case, and only such a case, may
carry a `mask`: regular expressions replaced in both responses, oracle and candidate,
before they are compared.

```json
{ "name": "create gets a usr_ id", "method": "POST", "path": "/users",
  "headers": { "content-type": "application/json" }, "body": "{\"name\": \"Kamil\"}",
  "mask": {
    "body": [["usr_[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}", "usr_<uuid>"]],
    "headers": { "etag": [[".+", "<etag>"]] }
  } }
```

`body` and each lower-case header name take a list of `[pattern, replacement]` pairs,
applied in order with `String.prototype.replace` and the `g` flag (`mask()` in
`difftest/lib.mjs`). Everything the mask does not replace is still compared exactly:
status, the other headers (`content-length` included), and the rest of the body. Write
the pattern for the shape of the value, not `.*`, so that a value of the wrong shape is
left alone and shows up as a difference; mask a header such as `etag` only when it hashes
a masked body. Cases without `mask` are compared as above. `corpus/cases/25-dynamic-modules.json`
is the only user so far. Static files need none: their `Last-Modified` and `ETag` come
from the files' modification times, and the oracle and the candidate serve the same
files in the same checkout, so they are compared as they are.

### JSON Web Tokens

A token that `JwtService.sign()` makes holds `iat`, the second it was signed in (and
`exp`/`nbf` computed from it), so real Nest and the binary sign different text unless both
answer in the same second. That is a time, not a random value, so it gets no mask (M11,
owner decision). A case whose answer holds tokens names the secret they are signed with,
`"jwt": { "secret": "..." }`, and `compareJwt()` in `difftest/lib.mjs` then reads every
token in each body (the text that matches
`eyJ[A-Za-z0-9_-]*\.[A-Za-z0-9_-]+\.[A-Za-z0-9_-]*`) and requires, for each side:

- the token **verifies**: its header names HS256, HS384 or HS512 and its signature is the
  HMAC of its first two parts with the case's secret;
- its payload is a JSON object, `exp` and `nbf` are numbers where present, and `iat`, if
  present, is a second between that side's request and its answer;

and, between the two sides:

- as many tokens, each header **byte for byte** (the JSON text as signed, key order
  included);
- the claims in the **same order** with the **same values**, except `iat`, `exp` and `nbf`;
- `exp - iat` and `nbf - iat` equal (a token's lifetime and delay, so `expiresIn: '5
  minutes'` must give 300 on both sides).

Then each token is replaced by `<jwt #n>` and the rest of the response is compared as
usual, byte for byte; an `etag` header is checked to be Express's weak ETag of that side's
own body and left out, since it hashes the token. Nothing else is relaxed: a token whose
signature does not verify, a claim of another value or order, or a different lifetime is
a difference. `node --test difftest/jwt.test.mjs` (in CI; 9/9 at `57473f4`) checks the comparison and its
negative controls: a changed claim, another `exp - iat`, claims reordered, a wrong secret,
an `iat` outside the request, another header, a missing token and a stale ETag are each
reported.

Tokens that the cases SEND (to `verify()` and to passport-jwt guards) are fixed text with
fixed `iat`/`exp` claims (valid ones expire in 2100). `difftest/apps/jwt/scripts/tokens.mjs`
and `difftest/apps/passport/scripts/tokens.mjs` sign them with the jsonwebtoken the app's
`@nestjs/jwt` loads: run without arguments, they check that every committed token is
reproduced; with `--write`, they write them into the cases file. Tools that print output
may shorten JWT-looking text, so move tokens with these scripts, never by copying printed
text.

## Current result

Against NestJS 12.6.3 / `@nestjs/platform-express` on Express 5.3.0 / Node 26:

- `difftest/apps/hello-world`: **29/29 matched**. The cases cover text, JSON, async,
  unicode, number and boolean replies; HEAD; case-insensitive routing; the optional
  trailing slash; percent-encoded paths; duplicate routes (the first one wins); the
  default status for each method; Nest's 404 body with the raw query; wrong method;
  OPTIONS; and `If-None-Match` / `Cache-Control: no-cache` freshness.
- `difftest/apps/params` (M1): **122/122 matched** (since M18 with 18 `ParseUUIDPipe`
  cases on `/uuid/*`: the default `'all'` and `version: '3'`, whose patterns changed in
  `@nestjs/common` 12.0.2 and 12.0.3). The cases cover route parameters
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
- `difftest/apps/pipeline` (M3b): **117/117 matched** (since M18 with 8 cases of a falsy
  `constructor` key, top-level and nested, which `@nestjs/common` before 12.2.0 lets
  through; appended after the trace case so its answer is unchanged; since the repairs before
  0.17.0 with 22 of a value that contains itself under `ValidationPipe`, made by a pipe, a
  guard or a parameter decorator, and the requests after it, and 28 of bodies up to 50,000
  levels deep: read, sent back, validated, converted to text, walked by a method that calls
  itself, each followed by an ordinary request). Guards, interceptors and pipes at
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
- `difftest/apps/providers` (M4): **44/44 matched** (since M18 with `/hooks/order`, the
  `onModuleInit` and `onApplicationBootstrap` order of five providers with property,
  constructor and mixed dependencies, which `@nestjs/core` 12.4.1 changed). Every custom provider kind under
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

- `difftest/apps/bootstrap`: **56/56 matched**. `app.setGlobalPrefix('/api/v1/', {
  exclude })` with every kind of exclusion: a plain path for all methods (`'health'`),
  `{ path, method }` for one method (`GET status/:code`), a legacy wildcard
  (`'legacy/*'`, which Nest converts to `legacy/{*path}`), a named wildcard for `DELETE`
  (`items/{*rest}`), and a mixed-case path with a trailing slash (`'Mixed/Case/'`). The
  cases check where each route is served (under the prefix or at the root, the prefix
  case-insensitive, `@Controller()` at the prefix itself with and without a trailing
  slash), and who answers a request no route matches: Nest's JSON 404 under the prefix
  and on an excluded route's path, Express's own HTML 404 page (`finalhandler`, with its
  `Content-Security-Policy` and `X-Content-Type-Options` headers and the path
  percent-encoded and HTML-escaped) everywhere else, as on the real Express app where
  Nest's not-found handler is mounted only there. The `UsersModule` checks
  `ClassSerializerInterceptor` on class-transformer entities: `@Exclude()`, `@Expose()`
  getters, `@Transform()` with `value`, `key` and `obj`, two transforms on one property,
  `toPlainOnly`/`toClassOnly` options, an entity nested in another and in a plain object,
  arrays, `null`, strings, `undefined` keys, a plain object with a falsy `constructor`
  key (dropped) and with a truthy one (class-transformer takes it for a class and throws:
  Nest's 500), the same entities without the interceptor (own properties only), and an
  ETag on a serialized body. The bootstrap also calls `app.enableShutdownHooks()`; the
  shutdown itself is checked by `difftest/shutdown.mjs` (below).

- `difftest/apps/serve-static` (M5): **60/60 matched**. `@nestjs/serve-static` with three
  roots and `app.setGlobalPrefix('api', { exclude: ['health'] })`. `public/` at the root
  with the defaults (a single-page app): every content type the files have (HTML, CSS,
  JavaScript, JSON, PNG byte for byte, no extension, an empty file), a space and a UTF-8
  name in the path, ranges (one, the last bytes, overlapping ones combined, two that are
  not, an unsatisfiable one on an empty file, which Nest's filter answers with `send`'s
  headers), `If-Modified-Since`, `If-None-Match: *` over a stale date, `Cache-Control:
  no-cache`, `If-Match`, an unreadable date; the `index.html` fallback for unknown paths
  (also for `HEAD`, a conditional request, and a failed precondition, which the
  `sendFile` callback answers as a 404 JSON body with `send`'s `text/html`), for an
  ignored dotfile, for `..` (send's 403 falls through) and for a directory without an
  index; directory redirects with the query kept; a malformed escape (send's 400 falls
  through, then the fallback route fails to decode its parameter, also for `POST`);
  `exclude`d paths left to Nest's 404 under the prefix, case-insensitively; `POST`
  outside the prefix reaching Express's own 404; the controller's routes (also the one
  excluded from the prefix, `/health`) before a file of the same name. `assets/` mounted
  at `/assets` without fallthrough: its own index, the redirect at the mount,
  case-insensitive mounting, `extensions` in order, `maxAge` and `immutable` (also on a
  206), a denied dotfile's 403, `ENOENT` as Nest's `Cannot GET` 404 (also for a
  directory without the index), 405 for other methods, send's 400 staying the error,
  and a path next to the mount. `docs/` under the global prefix (`useGlobalPrefix`)
  without validators, ranges or redirects, with dotfiles allowed and `readme.html` as
  the index: those options, the directory 404 falling through to Nest's 404, and the
  fallback serving docs' own `index.html` with `send`'s defaults. See
  `difftest/cases/serve-static.json`.

- `difftest/apps/cache-manager` (M5): **60/60 matched**. `@nestjs/cache-manager` under
  `app.setGlobalPrefix('v1')`: a global `CacheModule.register({ isGlobal: true, ttl:
  60_000 })` and a module with a `register()` of its own. Every handler counts its calls,
  so whether a response was a hit shows in its body as well as in `X-Cache`. The cases
  cover a miss then a hit; `HEAD` and `POST` not cached (no `X-Cache`); the query string,
  another order of the same parameters, a trailing slash and a percent-encoded parameter
  as other keys (`request.originalUrl` as sent); string responses; `null` and exceptions
  never stored (the 404 keeps `X-Cache: MISS`); `@CacheTTL(-1)` on a handler and on a
  class, `@CacheTTL(0)` winning over the class; `@CacheKey()` sharing one entry between
  a `GET` and a `POST`; the `CACHE_MANAGER` cache read by the interceptor's keys (prefix
  included), `set` (resolving to the value; negative, zero and module TTLs), `del`,
  `clear`, and a value planted by `set` answering the interceptor's next `GET`; the
  module's own cache, injected by the `Cache` class, holding its interceptor's entries
  and not the global ones, and surviving the global `clear`; a 304 on a hit. See
  `difftest/cases/cache-manager.json`.
- `difftest/apps/event-emitter` (M5): **42/42 matched**, stdout compared on every case.
  `@nestjs/event-emitter` with listeners in two providers of two modules and in a
  controller: one `order.created` runs nine listeners, whose order is the real
  package's (two prepended ones by priority, then priorities 10, 1, 0, 0, -1, -10, -10,
  ties in discovery order across modules, the controller last); a listener that throws
  an exception stops none and the emitter returns `true`; an async listener runs up to
  its `await` during `emit()` and finishes after the response's journal was read; one
  method listening to two events; `emit` with two arguments, without listeners
  (`false`), with `order.*` (no wildcards), with a number as the event, and `'error'`
  without a listener (a 500, also with a string payload); `emitAsync` resolving to the
  listeners' results with `undefined` for each that threw, `[]` without listeners, and
  rejecting for `'error'`; events emitted in `onModuleInit` and in an application
  provider's `onApplicationBootstrap` reaching nobody; a `ParseIntPipe` 400 and a 404
  emitting nothing; three concurrent orders. M11 added twelve cases. Four emit
  `order.flagged`, whose listeners throw (an `Error`, a message over two lines, an empty
  `RangeError`, a `TypeError` the application makes, and V8's `TypeError` without an
  order): each is logged and stops none of the others (the lines are compared by
  `logs.mjs`). Eight are caught errors of the emitter: `emit('error')` without a listener throws eventemitter2's own `Error`, whose
  text is read exactly, and `emitAsync('error')` rejects with a plain string, which is no
  `Error` (`instanceof Error` is false) and keeps its kind when caught, narrowed and
  thrown again. See `difftest/cases/event-emitter.json`.

- `difftest/apps/nest-new` (M9): **18/18 matched**. The app `nest new` scaffolds
  (`@nestjs/cli` 12.0.15, an ES module), unchanged but for its `serviceId`: the root
  route, `@nestjs/observe` wired with `createObserveModule()`, `ObserveModule.forRoot()`
  with the placeholder keys and `NestFactory.create(AppModule, { instrument })`. The
  cases show that Observe changes no response: the route, `HEAD`, a query string,
  `x-request-id` (also repeated) and a `traceparent` with Observe's `tracestate`,
  freshness, Nest's 404 and the methods with no route (`OPTIONS` without CORS), a
  malformed JSON body, a `GET` with a body, an encoded path, ten concurrent requests.
  See `difftest/cases/nest-new.json`.
- `difftest/apps/observe` (M9): **15/15 matched**. `@nestjs/observe` without the
  `instrument` option (`ObserveModule.forRoot()` with `process.env.X || placeholder`),
  under a global prefix, with a guard that denies, `ParseIntPipe`, a `TypeError` before
  and after a timer (Nest's 500), Express's and Nest's 404s, a `POST` echoing its body,
  a 129-character `x-request-id` and five concurrent requests. Its log lines are
  checked by `difftest/observe.mjs` ([below](#observes-log-lines)). See
  `difftest/cases/observe.json`.
- `difftest/apps/config` (M9): **76/76 matched**. `@nestjs/config` with two env files
  (`envFilePath: ['.env.local', '.env']`) and variables of the process
  (`cases/config.env.json`). The cases read each variable through `ConfigService.get`
  and through `process.env`: every dotenv parser case the app's `.env` holds (spaces,
  the three quotes and their escapes, comments with and without a space, empty values,
  `NAME: value`, values over several lines, an unterminated quote, `export`, a name
  whose `=` is on the next line, UTF-8), which file wins, the process winning over the
  files (an empty variable too), `load` with a plain factory and `registerAs()`,
  `forFeature()`, property paths into namespaces and arrays, own properties only
  (`constructor`, `__proto__`), defaults, `{ infer: true }`, `getOrThrow` (a missing
  key is Nest's 500). See `difftest/cases/config.json`.
- `difftest/apps/config-override` (M9): **10/10 matched**. `override: true` (the
  file's value replaces the process's), `skipProcessEnv` (not even `PATH` is read), an
  async `load` factory, `registerAs()` with a function passed by name, a `useFactory`
  provider reading `process.env` after the files, and `ConfigModule` imported by
  itself in a feature module. See `difftest/cases/config-override.json`.
- `difftest/apps/config-ignore` (M9): **6/6 matched**. `ignoreEnvFile: true`: only the
  process's variables are seen, through `get`, `getOrThrow`, `process.env` and a
  `useFactory` provider. See `difftest/cases/config-ignore.json`.

The `main.ts` apps (M9, since 0.3.0): each one's bootstrap is written the way
the [real-app corpus](../corpus/real/README.md) found real apps writing it, and
`difftest/startup.mjs` ([below](#startup-maints)) compares its startup too.

- `difftest/apps/bootstrap-forms`: **12/12 matched**. An exported `const` async arrow
  bootstrap, `const`s of literals and `process.env` reads in the entry file and the
  function, the port as `Number(process.env.PORT ?? DEFAULT_PORT)`, the global prefix
  from a `const`, `bufferLogs: true` and `abortOnError: false`.
- `difftest/apps/bootstrap-imported`: **6/6 matched**. The bootstrap imported from
  `server.ts`, whose `const`s it reads, and a prefix computed from `const`s at build time.
- `difftest/apps/cors-default`: **16/16 matched**. `app.enableCors()` with the
  middleware's defaults (any origin, preflights answered with 204 and the requested
  headers reflected), the host from `process.env.BIND_HOST ?? '0.0.0.0'`, and
  `bootstrap().catch()` exiting with 1.
- `difftest/apps/cors-options`: **19/19 matched**. The `cors` option of
  `NestFactory.create()` with a list of origins, `methods` and `allowedHeaders` as
  arrays, `exposedHeaders`, `credentials` and `maxAge`, under a global prefix; the host
  `'::'`.
- `difftest/apps/cors-continue`: **16/16 matched**. `origin: true` (the request's origin
  reflected) with `preflightContinue`, so preflights reach the routes; `exposedHeaders`
  naming `Vary`.
- `difftest/apps/cors-fixed`: **16/16 matched**. One fixed origin, `methods` as a
  string, an empty `allowedHeaders`, a zero `maxAge` and `optionsSuccessStatus: 200`.
  The four CORS apps share 16 cases: requests without an `Origin`, with an allowed one
  and with another, a route's own `Vary` and exposed header, `HEAD`, a JSON `POST`,
  malformed JSON, an `HttpException` and Nest's 404 with an `Origin`, and preflights
  (with requested method and headers, from another origin, without an `Origin`, with two
  request-headers lines, on a path with no route, with a body that does not parse);
  `cors-options` adds three for its list of origins.
- `difftest/apps/bootstrap-config`: **7/7 matched**. The port and host from
  `ConfigService` (`getOrThrow('app.port', { infer: true })`,
  `get('BIND_HOST', '127.0.0.1')`), a provider got with `app.get()` whose state the
  controller then shows (the same instance), `Logger` lines with `bufferLogs: true`.
- `difftest/apps/bootstrap-logger`: **4/4 matched**. The `logger` option with levels,
  `new Logger(context)`, the static `Logger`, `app.useLogger()` with levels, a `Logger`
  and `false`, the port from `app.get(ConfigService).get('PORT')`; its lines are
  compared by `startup.mjs`.

The M10 apps (since 0.4.0): each one covers the forms the 7 real apps that
reach their modules write most, and came with negative controls (below).

- `difftest/apps/params-custom`: **88/88 matched**. Decorators of the application made
  with `createParamDecorator()` (with and without `data`, used as a key, with pipes and
  `ValidationPipe` under `validateCustomDecorators`, a throw inside the factory, the order
  against guards and interceptors, the last parameter first), `ParseUUIDPipe` as a class
  and with the versions `@nestjs/common` 12.0.0's types allow, and the parse pipes'
  `errorHttpStatusCode` and `optional`. M18 moved its `version: 7` and `'all'` routes to
  `params-uuid`, so that it compiles at the floor.
- `difftest/apps/pipe-metadata`: **51/51 matched**. A pipe's `ArgumentMetadata`
  destructured, copied, passed on, printed and read by a base class; `metatype` compared
  with global classes and DTO classes; what TypeScript writes for 29 kinds of parameter
  types; `ValidationPipe` where that type is `Object` or `Function` in place of a class.
- `difftest/apps/builder-swc` and `builder-webpack`: **26/26 matched** each. The same
  controllers built with `"builder": "swc"` and `"webpack"`: the `metatype` of parameters typed
  with enums, aliases, types of another file and `import type`, what `ValidationPipe` makes of
  them, and the fields of a class. Nest's side is compiled one file at a time, by `@swc/core`
  or TypeScript's `transpileModule`, with the options of the Nest CLI (`difftest/nest-build.mjs`).
- `difftest/apps/params-uuid` (M18): **9/9 matched**. `ParseUUIDPipe` with `version: 7`
  and `'all'` (the nil, max and v8 UUIDs, wrong variants), options the `.d.ts` of
  `@nestjs/common` gains in 12.1.2: the `floor` job leaves it out by name below that
  release, where `nest build` fails too.
- `difftest/apps/logger-providers`: **10/10 matched**. `Logger` fields of providers and
  controllers (`X.name`, literals, `const`s, none, `{ timestamp: true }`) and the static
  `Logger`, at startup and per request; the lines themselves are compared by `logs.mjs`
  ([below](#logger-lines)).
- `difftest/apps/syntax`: **68/68 matched**. Optional chaining on `null`, `undefined` and
  a later nullish link; destructuring with defaults (not applied to `null`), holes, rest and
  strings by code points; parameter defaults of route handlers and callbacks; `for...of`
  over an array that grows while it is iterated, with `await`, `break` and `continue`;
  nested loops; `switch` with fall through, `default` in the middle, `NaN` and `await`;
  `typeof` of every kind; `instanceof` of an entity, a DTO, `Array` and an exception;
  `== null`; the 500s of destructuring `null` and iterating a number.
- `difftest/apps/module-scope`: **31/31 matched**. Module-level tables whose identity and
  mutations last across requests, enums with reverse mappings, colliding values and odd
  keys, `HttpStatus`/`RequestMethod` (also in `@HttpCode()`), top-level helpers (defaults,
  patterns, recursion, async, throws), the construction order of five providers and three
  controllers (static initializers at load, field initializers before constructor bodies,
  a base constructor before a subclass's fields), getters, statics, inheritance
  (`super.method()`, abstract methods called from the base, a subclass without a
  constructor injected through its base) and an entity chain with `instanceof`.
- `difftest/apps/exceptions`: **71/71 matched** (since M18 with 9 `errorCode` cases on
  `/codes/*`: built-in subclasses with and without a description, an empty code, an object
  body, and `HttpException` with an object and a string body, whose bodies differ below
  `@nestjs/common` and `@nestjs/core` 12.0.2). Caught built-in exceptions with string,
  object, array and no responses, `getStatus()`/`getResponse()` (the same object),
  `instanceof` along Nest's classes and JavaScript's error classes, rethrow and conversion
  from awaited methods, `finally` across `await` with an observable tick counter,
  `return`/`throw`/`continue` in `finally` replacing the completion, loops and nested
  `switch` through `finally`, `catch` without a binding, a returned promise not caught,
  `Promise.all`'s first rejection, a runtime `TypeError` caught and rethrown, and uncaught
  errors that are no `HttpException` (500).
- `difftest/apps/req-res`: **72/72 matched**. `@Req()` reads (`path`, `get()`, `referrer`,
  a guard's `req.user`, JSON and form bodies); `@Res({ passthrough: true })` with
  `status()` (also invalid and fractional codes), headers, `type()`, cookies and an
  exception keeping the headers; an owned response with `json`, `send` of text, objects,
  numbers, `null` and nothing, `end`, `redirect` negotiated on `Accept` (also `HEAD` and
  `301`), `sendStatus`, `ETag` and `If-None-Match`, a throw before and after sending.
- `difftest/apps/swagger` (its own `package.json`, `@nestjs/swagger` 12.1.3): **35/35
  matched**. Controllers, handlers, an entity and DTOs under every kind of decorator, with
  `const`s, enums, `getSchemaPath()`, `refs()` and `Object.values()` in the arguments;
  `ValidationPipe`'s whitelist and a second `forbidNonWhitelisted` pipe over DTOs with
  documented-only fields (which showed that `plainToInstance` must define every declared
  field first, fixed in both backends); excluded endpoints and controllers still served; a
  404 for `/api` and `/api-json`, since this app calls no `SwaggerModule.setup()` (M16's
  `swagger-setup` does). M11
  added `src/values/` (6 cases): a controller and a DTO whose decorator arguments use every
  argument shape accepted since then (shorthand properties, spreads of object literals,
  array elements, `+` of strings, spreads of array literal `const`s, a regular
  expression's `source`), served and validated as before.

The M11 apps (since 0.5.0): auth and caught errors, each with negative controls
(below).

- `difftest/apps/jwt` (its own `package.json`: `@nestjs/jwt` 12.0.5, `@nestjs/config`):
  **65/65 matched**. `JwtModule.register()` with module sign and verify options,
  `registerAsync()` with a factory over `process.env`, over `ConfigService`
  (`inject: [ConfigService]`, `config.get()`), async, over an application provider and
  with two injected instances, `JwtModule` imported by itself, `global` and
  `exports: [JwtModule]`; `sign` with `expiresIn` as a number and as `ms` strings (`'5
  minutes'`, `'7d'`, `'1.5h'`), claims, HS384 and HS512 with `keyid`, a secret per call and
  jsonwebtoken's errors as 500s; `verify` of a valid, expired, not yet active, badly signed
  and malformed token, a wrong issuer, an audience, `ignoreExpiration`, `complete`,
  `maxAge`, `algorithms` and a secret per call, a payload that is plain text, and one that
  is not JSON under a `typ: JWT` header (V8's `SyntaxError`, a 500); `verifyAsync`,
  `signAsync` round trips, `decode` (also `null` and throwing), a hand-written guard that
  sets `request.user`, and `payload.sub` and other names of `String.prototype` read on
  plain objects. Token answers are compared by the [JWT rule](#json-web-tokens).
- `difftest/apps/passport` (its own `package.json`: `@nestjs/passport` 12.0.2, passport
  0.7.0, passport-jwt 4.0.1, passport-local 1.0.0, `@nestjs/jwt` 12.0.5): **121/121
  matched**. passport-jwt strategies with every extractor (bearer, another scheme, a
  header, a query parameter, a body field, `fromExtractors`), `secretOrKey` from a literal,
  a `const` and `ConfigService`, `ignoreExpiration`, `issuer`, `audience`, `algorithms` and
  `passReqToCallback`; passport-local with its default and own field names (missing
  credentials are a 401, as through Nest's callback); `validate` returning a user, `null`,
  `false` or `[user, info]` and throwing `HttpException`s; `AuthGuard('name')` directly and
  as a base class: empty, with `canActivate` reading `@Public()` through the `Reflector` and
  calling `super.canActivate()` (awaited or not), with `handleRequest` overrides (`throw
  err`, `user || null`, `instanceof TokenExpiredError`, `throw err || new X()`,
  `super.handleRequest()`); `req.user`, `req.authInfo`, a custom `@CurrentUser()`; an
  unknown strategy (Node's 500); a login that issues a JWT, compared by the
  [JWT rule](#json-web-tokens). Since `7720ce8`, errors jsonwebtoken or passport-local
  throw instead of passing to their callback (a token whose payload is JSON `null`, a
  header `alg` that is no string, a local field path through `null`) are 500s with Nest's
  `ERROR [ExceptionsHandler]` line, with and without a `handleRequest` override, as in
  Node; payloads that are numbers, strings or arrays reach `validate`.
- `difftest/apps/caught-errors` (its own `package.json`): **71/71 matched**. Reading and
  printing caught errors: `e.message`, `e.name`, `String(e)`, `` `${e}` ``,
  `e.toString()`, `e?.message`, `e.message.length`, `e instanceof Error ? e.message :
  String(e)`, `throw new BadRequestException(e.message)`, `throw new Error(e.message)`, and
  `Logger`/`console` lines that print one (`this.logger.error('it failed', e)`,
  `this.logger.error(e)`, `this.logger.error(msg, e.stack)`, the static `Logger`,
  `console.error(e)`, `console.log(e)`), for errors of the application (empty, several
  lines, a `: ` in the message, `TypeError`, `RangeError`), eight `HttpException` shapes
  (options with a `cause`, an object response four levels deep, an empty message) and five
  jsonwebtoken errors; and a `TypeError` that V8 composes, tested with `instanceof` only:
  reading its text is refused at run time with a 500 and a log line, so no case reads it
  ([known differences](diagnostics.md#known-differences)). The lines are compared by
  `logs.mjs` ([below](#logger-lines)).

The M12 apps (since 0.6.0): the JavaScript standard library. None has a
`package.json` of its own; each case set was generated by a seeded script, and each app
came with negative controls (below). Node 26 is the oracle; CI runs Node 22, so the cases
avoid the inputs where the two differ (`stdlib-arrays` also matches 670/670 in engine mode
with Node 22.22.3 as the oracle, and `stdlib-node` 895/895 in both modes with Node 22.24.0
and 26.15.0). The workflows pin the exact
Node (22.24.0 in CI, 24.24.0 in the drift job): a patch release can change an answer, as
22.24.0 / 24.24.0 / 26.15.0 did for malformed base64 and hex (see
[Known differences](diagnostics.md)), and a runner resolves a bare `22` to whichever patch
it has cached.

- `difftest/apps/stdlib-strings`: **252/252 matched**. `String.prototype` methods (trimming,
  case mapping with the final sigma, `slice`/`substring`/`substr`, `indexOf` with odd
  positions, `padStart`/`padEnd`, `split` with a limit, `replace`/`replaceAll` with `$`
  patterns), `toFixed`/`toPrecision`/`toString(radix)`, `Math` rounding with `-0`,
  `Number.*`, `parseFloat`, the URI functions, `Boolean()`, `Array.isArray`, receivers
  typed `any` and V8's `TypeError`s for `null`. The cases avoid the 41 code points whose
  case mapping changed between Unicode 17 (Node 22) and 18 (Node 26).
- `difftest/apps/stdlib-date` (`cases/stdlib-date.env.json`: `TZ=UTC`): **317/317
  matched**. Getters and formats of `new Date(v)`, `Date.parse` (ISO forms, offsets,
  fractions, day overflow, `NaN`), `new Date(y, m, ...)` and `Date.UTC` with 2 to 7
  arguments, the 15 setters with every argument count, arithmetic and comparisons, JSON,
  `ClassSerializerInterceptor`, a `Date` as the response, `Date.now()` (derived facts only,
  no mask), console lines and receivers typed `any`.
- `difftest/apps/stdlib-collections`: **387/387 matched**. Random `Map`/`Set` operation
  sequences (`NaN`, `-0`, object identity, `'__proto__'`), `Array.from`, V8's errors, a
  `Map`, `Set` or iterator as the response, a service's and a module's `Map` across
  requests, 98 cases of iteration while the collection changes (`for...of`, `keys`,
  `values`, `entries`, `forEach`, `Array.from`, spreads) and 60 of `next()`, spreads and
  patterns stepping one iterator.
- `difftest/apps/stdlib-arrays`: **670/670 matched**. `sort`/`toSorted` over 19 sizes and
  patterns with consistent, inconsistent and mutating comparators, stability by key and
  default sorts of mixed values; 160 callback programs that change the array they iterate;
  144 calls of the other array methods with generated arguments; receivers typed `any`;
  `Object.keys`/`values`/`entries`/`fromEntries`/`hasOwn`; `JSON.stringify` with replacers
  and indents (70) and `JSON.parse` (43). In-place sorts of 2 to 7 elements use consistent
  comparators without call logs, or `toSorted`, because Node 22 and 24 call the comparator
  there with other pairs than Node 26 ([known differences](diagnostics.md#known-differences)).
- `difftest/apps/stdlib-node`: **909/909 matched**. `createHash`/`createHmac` with every
  supported algorithm and encoding, `Buffer.from`/`toString` in every encoding (malformed
  base64 and hex, lone surrogates), `Buffer` reads, JSON and printing, `node:path`, `URL`
  getters and `TypeError: Invalid URL`, `URLSearchParams` and `url.searchParams`,
  `Promise.allSettled`/`race`, `process.cwd()`, and since M20 `fs.readFileSync()` (a
  `Buffer` and each encoding, invalid UTF-8, a path relative to the working directory, a
  missing file and a directory as Nest's 500, a name with `..`) with `__dirname`. Random output (`randomBytes`,
  `randomUUID`) is compared by its shape with per-case masks. The cases use no URL that
  Node 22's URL parser (ada 2.9) reads differently.

The M13 apps (since 0.7.0): Postgres through TypeORM. Each has a
`package.json` of its own (`@nestjs/typeorm` 12.0.3, typeorm 1.1.3, pg 8.23.1; the root
lockfile lists them), a seed and a database declaration ([above](#a-database)), and
`TZ=UTC`; each count below includes `[db] statement log` and `[db] table dump`. typeorm
0.3.31 was checked outside the repository, where another version can be installed (npm
workspaces hoist one typeorm for all apps): the Node oracle with 0.3.31 against 1.1.3's
(responses and statement logs), then the binary built against 0.3.31 in a pair run
(`db.prepare`, the oracle and `lib.runCases` of this harness).

- `difftest/apps/orm-typeorm-basic`: **27/27 matched** (25 cases). `TypeOrmModule.forRootAsync()`
  with `ConfigService` and a URL, `DataSource` injected by type, `dataSource.query()` with
  and without parameters (node-pg's simple and extended protocol), node-pg's result types
  (`int8` and `numeric` as strings, dates, JSON, `bytea`, arrays) and parameter
  serialization, `UPDATE`/`DELETE` results, several statements in one query, server
  errors as `QueryFailedError`. With pg 8.21.0 installed 27/27 in both modes; with typeorm
  0.3.31 the Node oracle's responses and log were line-identical to 1.1.3's.
- `difftest/apps/orm-typeorm-root`: **7/7 matched** (5 cases). `TypeOrmModule.forRoot()`
  with fields from `process.env`, `@InjectDataSource()`, queries in `onModuleInit`, and
  `enableShutdownHooks()` with a query in `onApplicationShutdown` before the pool's
  `Terminate`.
- `difftest/apps/orm-typeorm-read`: **49/49 matched** (47 cases). Three entities with
  integer, uuid and string primary keys, numeric, bigint, jsonb, date, double and
  timestamptz columns, a named table and column, `@ManyToOne` with and without
  `@JoinColumn`, `@OneToMany`; `forFeature()` in two modules, `@InjectRepository()` in a
  service, and every find method with `select`, `where` (objects, arrays, operators,
  relation join columns), `order`, `skip` and `take`, `EntityNotFoundError` and TypeORM's
  other errors. With typeorm 0.3.31 and pg 8.21.0 (scrape-dojo's pair) 49/49 in engine
  mode; the 0.3.31 oracle differed from 1.1.3's only where `undefined`/`null` is in a
  `where`.
- `difftest/apps/orm-typeorm-write` (ES modules): **39/39 matched** (37 cases). `create`,
  `merge`, `save` of new, loaded, unchanged and changed entities (the transaction, the
  `RETURNING` columns, nullable columns set to `null`, booleans, JSON compared by value),
  `insert`, `update` and `delete` with ids, id lists and column criteria, and their
  errors. Its `masks` cover the create and update dates the server's clock writes.
- `difftest/apps/orm-typeorm-migrate` (CommonJS): **6/6 matched** (4 cases).
  `migrationsRun` with options from a helper function, a migration class and a
  `join(__dirname, ...)` glob of two files. With 0.3.31, 6/6 on an empty database and on
  one that already has the `migrations` table and one migration run.
- `difftest/apps/orm-typeorm-qb` (ES modules): **50/50 matched** (48 cases). Six
  entities, and the builder calls of the corpus's pwa-rss-reader `ArticleService` and of
  scrape-dojo: selects with aliases, where strings with `:name` and `:...list`, inner and
  left joins, ordering with `NULLS FIRST`/`LAST`, `skip`/`take` with and without joins,
  `getMany`, `getOne`, `getCount`, `getManyAndCount`, `getRawMany`, `getRawOne`, builder
  inserts with `orIgnore()`, updates and deletes. With 0.3.31, 50/50 in engine mode.

The M14 apps (since 0.8.0): Prisma 7.10.1 on Postgres. Each has a
`package.json` of its own (`@prisma/client`, `@prisma/adapter-pg` and `prisma` 7.10.1; the
root lockfile lists them), a Prisma schema (`prisma/schema.prisma`, generated before each
build, [above](#a-database)), a seed and a database declaration, and `TZ=UTC`; each count
below includes `[db] statement log` and `[db] table dump`. Every app is an application
class `PrismaService extends PrismaClient` with `super({ adapter: new PrismaPg(...) })`.
The apps with relations or transactions give the pool one connection (`max: 1`): Prisma
starts a level's child queries at once, and with several connections which statement
lands on which connection depends on timing in Node itself (two oracle runs of one build
differed), so the ordered per-connection log would flake.

- `difftest/apps/orm-prisma-read`: **43/43 matched** (41 cases, 7 of them of query
  arguments that nest deeply). The client with
  `ConfigService`'s URL and `max: 4`, `$connect()` in `onModuleInit` and `$disconnect()`
  in `onModuleDestroy`, a query inside the service itself; `findUnique`, `findFirst` (and
  `OrThrow`), `findMany`, `count` with scalar filters, `select`, `orderBy`, `take`/`skip`;
  an enum with `@map`, `@@map`/`@map` names, Float, Int, Boolean, DateTime(3),
  Timestamptz(3), Json and nullable columns.
- `difftest/apps/orm-prisma-relations`: **62/62 matched** (60 cases). A schema modelled on
  the corpus's canvhq (users, sessions, organizations, members, invitations, projects,
  boards, files, a ledger with Decimal, BigInt and Bytes columns): nested `select` of
  to-one and to-many relations with their own `where`/`orderBy`/`take`, `include` three
  levels deep, `omit`, `_count`, `orderBy` a relation's field, `some`/`none`/`every`/`is`,
  `cursor`, `distinct`, `aggregate`, `groupBy`, Decimal and Bytes values.
- `difftest/apps/orm-prisma-write`: **56/56 matched** (54 cases). `create` with nested
  `create`/`connect`/`connectOrCreate`, `createMany` (`skipDuplicates`),
  `createManyAndReturn`, `update` with `increment`/`decrement` and relation
  `set`/`disconnect`, `updateMany`, `updateManyAndReturn`, `upsert` (canvhq's, on a compound id), `delete`, `deleteMany`; `@updatedAt`,
  `now()`, `uuid()`, `cuid()` and an implicit many-to-many table; P2002, P2003 and P2025
  caught (`code`, `meta`, `name`) and uncaught; `$queryRaw`/`$executeRaw` as tags and of
  `Prisma.sql`, `Prisma.join`, `Prisma.raw`, the `Unsafe` forms and raw value types. Its
  `masks`, `generated` and `logMasks` cover the client's timestamps and identifiers.
- `difftest/apps/orm-prisma-tx`: **30/30 matched** (28 cases). `$transaction(async (tx) =>
  ...)` with `tx` passed to another provider's methods (typed `Prisma.TransactionClient`)
  and a `ForbiddenException` rolling back, a loop over `tx`, `Serializable` with `$queryRaw
  ... FOR SHARE` and a `ConflictException`, P2025 inside, a non-async callback returning
  another method's promise, `ReadCommitted` with `$executeRaw`, `$queryRawUnsafe` and
  `createMany`, P2002 caught outside and uncaught, a synchronous throw, a `timeout` of
  300 ms against a 900 ms delay, a `maxWait` of 200 ms while the only connection is held,
  and a committed `tx` used again (each P2028); since 0.17.1, 40 methods or transactions
  started with `Promise.all` on one connection, with the ids each one got. The statement log holds every
  `BEGIN`, `SET TRANSACTION`, `COMMIT` and `ROLLBACK`.

M15 (0.9.0) added six apps for the bootstrap read as application
code, each also run under Node 22.24.0, CI's Node, in both modes:

- `difftest/apps/bootstrap-code` (`cases/bootstrap-code.env.json`): **14/14 matched**. A
  `setupApp(app)` helper in another file sets the global prefix with an excluded route,
  a global `ValidationPipe` and, inside an `if`, a global interceptor; `createApp()` in
  another file returns the application to a `let app` assigned in a `try`; CORS options
  computed at startup from the environment (a split and trimmed origin list with
  `credentials`, methods from a computed array, `maxAge: Number(...)`). The cases cover
  the wrapped routes under the prefix, the excluded route, the whitelist, the reflected
  and refused origins, preflights, CORS on a 404 and `HEAD`.
- `difftest/apps/express-settings` (`cases/express-settings.env.json`): **67/67
  matched**. `trust proxy` as `loopback` (`X-Forwarded-For` walked to the first untrusted
  hop, spaces, empty and garbage entries, IPv6, `X-Forwarded-Host` cut at the comma),
  `x-powered-by` off, a strong `etag`, `rawBody: true` with `useBodyParser()` for JSON
  (1kb), urlencoded (`extended: false`, 200 bytes), text (a limit from the environment)
  and raw, a JSON parser of its own under `/hooks` (case-insensitive mount, first in the
  stack), and `useStaticAssets()` under a prefix (caching, conditional requests, `HEAD`,
  ranges, directory redirects, index files, dotfiles, traversal), mounted before
  `enableCors()`.
- `difftest/apps/express-defaults` (`cases/express-defaults.env.json`: `PROXY_HOPS=1`):
  **16/16 matched**. The settings on
  `app.getHttpAdapter().getInstance()` (one trusted hop, `x-powered-by` kept, `query
  parser` off, `etag` off), and the application's own `express.json()` (30 bytes, `strict:
  false`) under two paths, which makes Nest skip its own JSON parser everywhere while its
  urlencoded parser still runs, with `rawBody`.
- `difftest/apps/bootstrap-app-logger`: **4/4 matched**. The application's own logger
  from `await app.resolve()` with `bufferLogs: true` in a one-module application; its
  lines are printed by the application itself, so `startup.mjs` and `logs.mjs` compare
  them (below).
- `difftest/apps/bootstrap-app-logger-routes`: **5/5 matched**. The application's own
  logger from `app.get()` without `bufferLogs`, in two modules, with
  `setGlobalPrefix('api', { exclude: ['health'] })` and a controller without routes; the
  cases cover `PUT`/`DELETE` routes that log through it.
- `difftest/apps/middleware` (`cases/middleware.env.json`): **38/38 matched**. An inline
  middleware, a named one (`noindex`) and an async one that sets `req.tag`; a mount under
  a list of paths (`req.url` without the mount, `req.originalUrl` whole); a gate with
  `res.status(403).json()`, `res.redirect()`, `next(new ForbiddenException())`,
  `next(new Error())`, a throw, an error middleware that answers and one that recovers
  with `next()`; `Vary` appended; CORS after the middleware; a JSON parser under a path;
  helmet's defaults and helmet with options (on a 404 too, case-insensitive mount);
  cookie-parser with plain, quoted, badly escaped, duplicate, integer-key, `__proto__`,
  `j:`, signed, tampered, other-secret and non-ASCII cookies.
- `difftest/apps/zone-abort`, `zone-rethrow`, `zone-abort-plain`, `zone-rethrow-plain`
  (M16, no `package.json`): **5/5 matched** each. Nest's ExceptionsZone: the same routes (a
  greeting from a provider and a factory, an encoded name, JSON under and over a 1 kB
  `useBodyParser()` limit, malformed JSON) under the default `abortOnError` with
  `bufferLogs` and a `.catch()` handler, `abortOnError: false` with the same, and both
  without a buffer or a handler; each wraps `create()` in a `try` that logs and
  rethrows. What a failed start does is in their 22 startup scenarios (below).
- `difftest/apps/zone-load` (M16): **5/5 matched**. A throw while the files load (module
  code, `new X()` of a decorator, a dynamic module's argument) ends the start with status
  1, not the `.catch()` handler's; its 3 startup scenarios check it.
- `difftest/apps/swagger-setup` (M16; `cases/swagger-setup.env.json`):
  **76/76 matched**. Every artifact of `SwaggerModule.setup()`: the UI page, the init
  script and its doubled path, the JSON and YAML documents; swagger-ui-dist's files (css,
  the bundle, a png, a `.map`) with 304, 206, 416, 412 and `HEAD`, a dotfile and a
  traversal; the stock-file guard for `GET`, `HEAD`, `POST` and `DELETE` on `index.html`
  and `LICENSE`; 404s inside and outside the `api` prefix and `OPTIONS`; a second setup
  with `useGlobalPrefix`, a custom title and `jsonDocumentUrl`; a setup under an `if` of a
  variable (`SWAGGER_EXTRA=on`) and one whose variable is unset; a DTO documented by the
  compiler plugin with JSDoc comments, an enum and `ValidationPipe`'s whitelist. The
  oracle is built by `difftest/nest-build.mjs`, which emits like `@nestjs/cli`'s tsc
  compiler with the plugin (byte-identical to `nest build` on `11-swagger` and
  e-invoice-eu). Also 63/63 in both modes at the floors (core, common, platform-express
  12.5.0 and swagger 12.1.2, a scratch install), where the guard refuses every method.
- `difftest/apps/sample-11-swagger` (M16, its own `package.json`): **22/22 matched**.
  nestjs/nest's `11-swagger` sample, its sources unchanged except
  `listen(process.env.PORT ?? 3000)` and `node` in the tsconfig's `types`.
- `difftest/apps/multer` (M16, its own `package.json`): **109/109 matched**. Uploads with no module options (the
  file object, `raw` JSON with a Buffer, latin1 and `filename*` names, `preservePath`,
  field charsets, append-field's nesting, arrays and gaps, `__proto__` and
  `constructor[prototype]` fields, nesting 32, the array index limit); errors (no
  boundary, `multipart/mixed`, truncated bodies, malformed headers, JSON, urlencoded or no
  body, preamble and epilogue, LF-only lines); `MulterModule.register()` limits (file
  size 413, files, fields, field size, field name size, `maxCount`, e-invoice-eu's
  `FileFieldsInterceptor` form with its handler's 400s, a route's limits over the
  module's, `defParamCharset`); `registerAsync()` limits from an injected service;
  `ParseFilePipe` (by class, sizes at the boundary, a message and 422, type alternatives
  and 415, `errorMessage`, arrays, files by field), `memoryStorage()`. Since M16b
  `src/detect.controller.ts` (`/detect/*`, 27 cases) has `FileTypeValidator` read the
  bytes of generated PNG, JPEG and GIF files: detected, not detected and 1-byte files,
  `fallbackToMimetype` with and without Nest's suffix, `skipMagicNumbersValidation` with
  the fallback (no suffix), `overrideMimeType` (the handler's echo, and a later validator
  that skips the bytes reading the overridden type), `errorMessage` with 415, the regular
  expressions `/^image\//` and `/png$|^text\/plain/` from a `const`, `FilesInterceptor`
  arrays through both validators (size first, then type) and a `FileFieldsInterceptor`
  object. Case bodies are written as `multipart` parts or `bodyBase64`
  (`difftest/lib.mjs`).
- `difftest/apps/sample-29-file-upload` (M16, its own `package.json`): **20/20 matched**.
  nestjs/nest's `29-file-upload`, unchanged except `listen(process.env.PORT ?? 3000)` and
  `node` in the tsconfig's `types`; since M16b its two `addFileTypeValidator()` calls read
  the file's bytes as in the sample (until then the copy set `skipMagicNumbersValidation:
  true`). Its 6 e2e cases and 14 more, among them a JPEG to `fail-validation` (the
  detected type in the message) and, since M16b, a `.json` sent as `image/jpeg`, a 0-byte
  file, a PNG sent as `image/jpeg` and a PNG to `fail-validation`.
- `difftest/apps/einvoice-nest` (M16; `cases/einvoice-nest.env.json`: `MAX_SIZE_MB=1`):
  **28/28 matched**. e-invoice-eu's Nest layer: its `main.ts` (Swagger setup, the port
  from `ConfigService`), `AppModule` with its `LoggingInterceptor` verbatim, the config
  module and its `ConfigService` subclass, `providers: [Logger]` and injected loggers,
  `MulterModule.registerAsync()` over the config service, and the controllers verbatim
  except the library calls, which application code replaces (the format list, a mapping
  that writes `fields[count] = {...}`, an XML generator answering with
  `Buffer.from(...)`, a `RangeError` standing for ajv's `ValidationError`).
- `difftest/apps/sample-19-auth-jwt` (M16, its own `package.json`): **24/24 matched**.
  nestjs/nest's `19-auth-jwt`, unchanged except the port and `node` types: login (200,
  401, urlencoded), `@Public()` with a bad token, the profile with valid, expired,
  not-yet-valid, foreign-secret, HS512, string-payload, `Basic`, lower-case, two-space,
  empty and third-part tokens. Tokens come from `scripts/cases.mjs` (run it to check,
  `--write` to regenerate).

The M17 apps (`@nestjs/throttler` pinned at 6.8.0, `@nestjs/schedule` at 12.0.4, each with
its own `package.json`), also under Node.js 22.24.0 in both modes:

- `difftest/apps/throttler` (M17): **46/46 matched**. `ThrottlerModule.forRoot([...])`
  with `seconds()`, `ThrottlerGuard` as `APP_GUARD`: a limit of 3 with its
  `X-RateLimit-*` headers, the 429 with `Retry-After` and again while blocked, one key per
  handler, `@Throttle()` with a `const` of `minutes(1)`, a `blockDuration`, a limit
  without a `ttl`, a throttler name the module has not, `@SkipThrottle()` on a class and
  `@SkipThrottle({ default: false })` on a handler, the default tracker under `trust
  proxy` for IPv4, IPv6 (masked to /64), IPv4-mapped, NAT64 and zoned addresses, and
  `ThrottlerException` thrown by the application and tested with `instanceof`.
- `difftest/apps/throttler-named` (M17): **19/19 matched**. `forRootAsync()` with three
  named throttlers listed out of order (the guard sorts them by `ttl`), `errorMessage`,
  `setHeaders: false` on one throttler, the guard twice (`APP_GUARD` and `@UseGuards()`),
  and a 429 that keeps the headers set before the throw. It type-checks against 6.6.0's
  and 6.7.0's declarations too (`imports: []`, no `ipv6SubnetPrefix`), which the `floor`
  job compiles it with.
- `difftest/apps/throttler-guard` (M17): **16/16 matched**. Classes that extend
  `ThrottlerGuard` and override `getTracker` (with `super.getTracker(req)`), `generateKey`
  (one key shared across routes), `shouldSkip`, `throwThrottlingException` (a 418, and
  one that does not throw), `getErrorMessage` and `canActivate` (with
  `super.canActivate(context)`), and one `concurrent: 5` case, compared as a multiset.
  Every window is at least 15 s (a block 5 s) and each limit is reached within a few
  requests, so no case depends on timing.
- `difftest/apps/schedule` (M17): **17/17 matched**. Jobs on a controller and a
  provider: timeouts fired in delay order (an empty name, an async one), the registry's
  names in registration order (controllers first; unnamed jobs are UUIDs, an empty timeout
  name stays `''`, an empty cron name becomes a UUID; the app answers a UUID as `<uuid>`), `doesExist()`
  for each kind, every-second cron jobs in the process zone, `Asia/Seoul` and `utcOffset:
  540` with their one `undefined` argument, a disabled job, `getCronJob().stop()`,
  `start()` and `lastDate()`, `deleteInterval()`, `deleteTimeout()`, `deleteCronJob()`
  (twice: the second throws), and Nest's errors for missing names as 500s.
- `difftest/apps/sample-27-scheduling`, `schedule-jobs`, `schedule-shutdown` (M17): no
  routes or no cases; compared by `difftest/schedule.mjs`
  ([below](#scheduled-jobs-difftestschedulemjs)).

The M17b apps (since 0.14.0), also under Node.js 22.24.0 in both modes:

- `difftest/apps/timers` (M17b, no `package.json` of its own): **11/11 matched**. Node's
  timer globals with callbacks: `order` (delays coerced as Node 26 does, `0`, negative,
  `NaN`, none, above 2³¹−1, a string, then expiry and creation order, equal deadlines across
  `setTimeout` and `setInterval`), `fractions` (`10.9`, `'10.5'` and `20.999` wait
  their whole milliseconds and fire in creation order with `10` and `20`, also after
  `refresh()` and for the promise of a delay), `made-in-a-tick` (a timer an
  interval's callback makes 3 ms into its first tick fires before the second tick, as Node's
  list per delay keeps it), `closures` (constants, `for...of` constants, a `forEach`
  parameter and a route's `@Query`, a field `this.counter += 10`, a shared object mutated
  after the timer is made, an `async` callback, a timer made in a timer, a callback parameter
  that is `undefined`), `interval` (one that clears itself on its third tick through a field,
  one cleared from outside), `clear` (either kind, `undefined`, the same `Timeout`), `refs`
  (ten `hasRef()` flags through `ref`/`unref`/clear/fire, and an unref'd interval of
  `onModuleInit`), `refresh` (a pending timer restarted, a fired one run again, a cleared one
  staying cleared), a timer made by one request and read by the next, a startup interval.
  Its crash paths are `schedule.mjs` scenarios (below).
- `difftest/apps/schedule-dynamic` (M17b): **18/18 matched**. Jobs made at run time with
  the root's cron 4.4.0: `new CronJob(...)` started, added with `addCronJob()` (`isActive`,
  `isCallbackRunning`, `nextDate()` within a second, `lastDate()`, the registry's names), a
  second one under the same name (Nest's 500), `nextDate()` in zones and UTC offsets with
  the `DateTime` conversions (`UTC` writes `Z`, `Etc/UTC` `+00:00`), `nextDates(n)`,
  `CronTime`'s `getNextDateFrom()` around DST changes, `sendAt()` and `getTimeout()`, cron's
  error messages (and one escaping a route: 500), `setTime()` on a running and a stopped job,
  `runOnInit` and `fireOnTick()`, a `waitForCompletion` job skipping a tick, `addInterval()`/`addTimeout()` with `setInterval()`/
  `setTimeout()` and `getInterval()`/`getTimeout()` returning the same object, deletes that
  freeze the ticks, and since b4 three cases with `difftest/cases/schedule-dynamic.env.json`:
  `@Cron()` expressions and zones read from the environment (`??` keeps an empty zone, `||`
  falls back), `fireOnTick()` and an unawaited `stop()`.
- `difftest/apps/schedule-cron-442` (M17b, its own `package.json` with `cron` 4.4.2 and no
  `@nestjs/schedule`, so npm nests that copy under the app): **3/3 matched**.
  `getNextDateFrom()` around DST changes as 4.4.2 answers (New York and Sydney, both
  directions, a half hour, daily jobs in four southern and northern zones) and a
  `CronJob.from()` job started, ticking and frozen by `stop()`.

The M20 apps (released in 0.16.0), each case an `sse` case (see
[Adding cases](#adding-cases)) unless it says otherwise:

- `difftest/apps/sse` (no `package.json` of its own): **21/21 matched**. `@Sse()` routes:
  `interval(150)` through `take(4)` and `map` (the head in order, the first `\n`, the ids,
  JSON data, the end); every `MessageEvent` field (string and JSON data, `event:`, an id
  and a type with CR or LF taken out, `retry:`, multi-line data split at `\r\n`, `\r` and
  `\n`, comments, a comment with data, `data: null`, an empty `type`, an explicit id that
  does not use up the counter, arrays, non-ASCII text); `from(value)` through `filter` and
  `map` with their indexes; `EMPTY`; `take(0)`; `timer(200)`; `tap`, `filter` and `map` in
  order; errors after the headers (an HttpException's message, a plain `Error`'s
  `Internal server error`, an object response) and before them (the exception filter's 400
  and 404); a second value failing while the first is written; `@Header()` and
  `@HttpCode(201)` (the route's headers before Nest's, `Cache-Control` replaced in its
  place); an async handler; one object emitted twice (two ids);
  a client that leaves after 500 ms and a later case showing the interval stopped then;
  three clients at once, each with its own ids; HEAD; POST (no route of `@Sse()`). The
  five `interval(150)` cases with a body read in 150 ms buckets, so each tick sits at a
  bucket's centre: in 100 ms buckets the first tick lies on the rounding edge, and the
  binary, which reaches the subscription about 2 ms sooner than Nest, landed one bucket
  early on a CI runner.
- `difftest/apps/sse-values` (no `package.json` of its own): **10/10 matched**. Values
  that are no `MessageEvent` (strings, numbers, booleans) and `data` that is no string,
  and errors after the headers: a plain `Error`, a `TypeError`, an `HttpException` with a
  list of messages. `difftest/logs.mjs` compares `RouterResponseController`'s `ERROR`
  lines of the same app (a scenario of its own). Left out below `@nestjs/core` 12.1.3 by
  the drift job (`LEFT_OUT`): there a number or boolean as data stalls Nest's stream.
- `difftest/apps/sample-28-sse` (its own `package.json`): **6/6 matched**. nestjs/nest's
  `28-sse` unchanged but `app.listen(process.env.PORT ?? 3000)` and `node` in
  tsconfig.json's `types` (the workspace's @types/node 24; the sample's 26.x path
  declarations are checked by `crates/nest-ultrafast-cli/tests/node_files.rs`): `GET /`
  (the `index.html` that `nest-cli.json`'s assets copy to `dist/`, which the difftest
  build copies too) and its HEAD, `/sse` for 3.4 s in 250 ms buckets (an event every
  second), a client that leaves after 1.5 s, two clients at once, a 404.
  `difftest/shutdown.mjs` also sends this sample `SIGTERM` while a client reads `/sse`
  (`forceCloseConnections: true`): the process ends at once in both, the client got its
  event and the connection closed without the chunked body's end.

`sse` and `sse-values` also match at six `@nestjs/core`/`common`/`platform-express`
releases (12.0.1 with common 12.0.0, 12.1.2, 12.1.3, 12.2.0, 12.5.0 and 12.7.6, express
5.2.1 below 12.2.0) in both modes, `sse-values` from 12.1.3 on, through the release
switches S1 (`sseMessageCopy`) and S2 (`sseErrorEvent`).

- `difftest/apps/sample-35-zod-validation` (its own `package.json`, zod 4.6.7): **20/20
  matched** (M21). nestjs/nest's `35-zod-validation` unchanged but the port and `node` in
  tsconfig.json's `types`: `POST /cats` with valid bodies, unknown keys (stripped), every
  kind of wrong field (`received NaN`, `received Infinity`, a fraction for `.int()`, a
  string too short, an array for an object), several issues at once, a non-JSON body,
  `GET /cats`.
- `difftest/apps/sample-36-valibot-serializer` (its own `package.json`, valibot 1.5.0):
  **3/3 matched**. nestjs/nest's `36-valibot-serializer` unchanged but the port and `node`
  in tsconfig.json's `types`: the serialized users through `v.transform()`.
- `difftest/apps/standard-schema-zod` (zod 4.6.7): **54/54 matched**. The pipe at
  controller, handler and parameter level (`@Body('key', { schema, pipes })`), `@Query()`
  and `@Param()` schemas (a repeated query key as an array), `transform: false`,
  `errorHttpStatusCode: 422`, `maxErrorMessagesLength` cutting after the first of three
  issues, `Infinity`, every builder and method of the subset (code points of astral
  characters, `z.enum`, `z.literal`, optional and nullable), a shape naming another
  schema `const`, and the serializer over objects, arrays, `null` and a refused value
  (Nest's 500 and log line), objects of built-in classes under a schema (`Date`, `Map`, `Set`,
  `URL`, `Buffer`), an object that contains itself (each followed by a request that must be
  answered: `lib.mjs` gives a request 60 s), an astral key and an enum's order.
- `difftest/apps/standard-schema-valibot` (valibot 1.5.0): **22/22 matched**. The global
  pipe and interceptor, `@SerializeOptions({ schema })` of handler and class, nested
  transforms, valibot's messages (`Invalid key`, `Invalid type` with the received value
  as valibot prints it), path keys, an array taken as an object, and a `Date` and a `Map`.

These four also match under Node.js 22.24.0 and 24.24.0, and at `@nestjs/common` 12.0.0
(core and platform-express 12.0.1, express 5.2.1), 12.4.2 and 12.7.6, in both modes,
through the release switches V1 (`schemaPathKeys`), V2 (`schemaMessagesCut`) and V3
(`schemaItemsInTurn`). The oracle tests `zod.rs` and `valibot.rs` follow the installed
`@nestjs/common` too (`tests/schema_oracle/mod.rs` derives V1 and V2 from its version) and pass
at 12.0.0, 12.4.2, 12.5.0 and 12.6.3. The edge apps pass `maxErrorMessagesLength` `as object` so that
they compile against 12.0.0's types, where Nest ignores the option.

- `difftest/apps/sample-10-fastify` (its own `package.json`, `@nestjs/platform-fastify`
  12.6.3): **20/20 matched** (M23). The official sample; the one change is the port.
- `difftest/apps/fastify-edge`: **299/299 matched** (M23). Where Fastify and Express
  differ: every kind of reply, find-my-way's matching, the content type parsers and their
  errors, fast-querystring, the request in guards and interceptors.
- `difftest/apps/fastify-prefix`: **29/29 matched** (M23). A global prefix with excluded
  routes, a host and a callback of `app.listen()`, raw UTF-8 in a target; also in
  `startup.mjs` and `logs.mjs`.
- `difftest/apps/sample-17-mvc-fastify` (its own `package.json`, @fastify/static 10.1.12,
  @fastify/view 12.0.1, handlebars 4.7.10): **15/15 matched** (M23). nestjs/nest's
  `17-mvc-fastify` unchanged but the port: the page, `HEAD`, the static file, the 404s.
- `difftest/apps/fastify-static`: **445/445 matched** (M23). Six static mounts with other
  options beside routes under their prefixes: paths and their spellings, percent-decoding,
  methods, conditions, ranges, content types, files without permission, files made and
  removed while the servers run. What another case of a name answers depends on the file
  system, on both servers alike.
- `difftest/apps/fastify-views`: **66/66 matched** (M23). How a view's name finds its file,
  every kind of handler result as data, properties that are not own, statuses and headers,
  blocks and whitespace, views that change while the servers run, under a global prefix.
- `difftest/apps/fastify-views-production` (`cases/fastify-views-production.env.json`:
  `NODE_ENV=production`): **111/111 matched** (M23). Templates kept after an edit and a
  deletion, a missing view that is not, and the 51st view that pushes out the first.

The four of static files and views also match under Node.js 22.24.0 and 24.24.0, and with `@nestjs/*` 12.6.2,
@fastify/static 10.1.10, @fastify/view 10.0.0 and handlebars 4.7.6, with 12.6.3 and
@fastify/view 11.0.0, with 12.7.0 and 11.1.1, and with 12.7.6 and the newest of each.
- `difftest/apps/fastify-packages`: **59/59 matched** (M23). The packages accepted on
  Fastify: `@nestjs/jwt`, `@nestjs/event-emitter`, `@nestjs/schedule` with `cron`, the
  decorators of `@nestjs/swagger`, zod and valibot.
- `difftest/apps/fastify-typeorm` (**31/31**) and `difftest/apps/fastify-prisma` (**30/30**,
  M23): Fastify's query, parameter and form objects handed to TypeORM and to Prisma, with
  the statement log and the table dump.
- `difftest/apps/bootstrap-top-level` and `difftest/apps/fastify-top-level`: **6/6 matched**
  each (M23). `const app = await NestFactory.create()` at the top level of `main.ts`, and
  methods called in place on what `app.get(X)` returns.
- `difftest/apps/uploaded-file` (**63/63**) and `difftest/apps/fastify-uploaded-file`
  (**44/44**, M23): `@UploadedFile()` and `@UploadedFiles()` of what a guard, a middleware
  or a decorator put on the request, and `ParseFilePipe` over it.
- `difftest/apps/sse-middleware` (**66/66**) and `difftest/apps/sse-cors` (**73/73**, M23):
  the heads of `@Sse()` streams behind application middleware and `app.enableCors()`.
- `difftest/apps/sample-15-mvc` (its own `package.json`, hbs 4.4.0): **9/9 matched** (M22).
  nestjs/nest's `15-mvc` unchanged but the port: the rendered page, `HEAD`, `304`, and the
  static files beside it.
- `difftest/apps/views` (M22): **31/31 matched**. Two views directories, the default layout
  and one named in the data, escaping, every kind of value, blocks and whitespace, async
  handlers, `@HttpCode()`/`@Header()`, an interceptor's data, data that is no object, a
  missing view and a missing layout, `settings` in the data, an object the application keeps
  (`_locals`, switch W1), and `write` cases: a view that changes, goes away and comes back
  as a folder's index while both servers run. `difftest/logs.mjs` compares its error lines.
- `difftest/apps/views-production` (`cases/views-production.env.json`:
  `NODE_ENV=production`): **7/7 matched**. Views and layouts kept as first rendered, a
  missing view not kept, `cache: false` in the data; no `app.setBaseViewsDir()`.
- `difftest/apps/views-extension`: **11/11 matched**. No `app.setViewEngine()`: the views
  are named with their extension. Request data with a `toString`, `valueOf` or `toHTML` that
  is no function (switch W2), and a views directory given as an array of one, which
  `logs.mjs` compares in the missing view's line.

These four also match under Node.js 22.24.0 and 24.24.0, and at platform-express 12.0.1
(express 5.2.1, hbs 4.1.1 with handlebars 4.7.6), 12.4.2 (hbs 4.3.1), 12.5.0 and 12.7.6,
in both modes.

**Negative controls (M22).** With `&#x27;` changed to `&#39;`, `runtime/tests/hbs.rs` failed
and `views` gave 30/31; with `Failed to lookup view` changed, the runtime's unit test and
`logs.mjs` failed; with W1 ignored, `views` gave 30/31 at 12.0.1 and 12.4.2; with the
production cache off, `views-production` 3/7; with `{{#with}}` let through by the build's
check, `hbs.rs` found 281 templates on which the build and the runtime disagree. The tree was
restored after each.

**Negative controls (M21).** With zod's `expected int` changed to `expected integer`,
`runtime/tests/zod.rs` found 382 of 39,600 values differing and `sample-35-zod-validation`
gave 19/20; with valibot's `Invalid key` changed to `Invalid entry`, `tests/valibot.rs`
13,495 of 36,300 and `standard-schema-valibot` 14/19; with the pipe handing on the
unstripped value, `sample-35-zod-validation` 18/20; with V1 ignored, the runtime's unit
test of the messages failed. The tree was restored after each.

**Negative controls (M20).** With each write sent as its own chunk (no merging of what
Node corks until the next tick), `sse` gave 14/21 (the synchronous `of()` and `from()`
streams, `tap`, an error after the first event, `@Header()`, the async handler and the
object emitted twice: chunk boundaries); with the subscription kept open when the client
leaves, 20/21 (`... has stopped the interval`: the ticks went on). Header-name case is
not something the transcripts can catch: names are compared case-insensitively, and the
binary's HTTP layer writes them in title case
([Known differences](diagnostics.md#known-differences)).
Repeated once chunk boundaries were compared only under a Node that coalesces chunked
writes (at `6539c8b`, engine mode, and native for the first control under 24.24.0 and the
second under 22.24.0): the chunk per write gives `sse` 14/21 and `sse-values` 0/4 under
Node 26.15.0 and 24.24.0 and passes under 22.24.0, which sends a chunk per write itself;
the kept subscription gives `sse` 20/21 under all three.

**Negative controls (M16).** With the zone's `exit(1)` replaced by a rethrow, `zone-abort`
gave 3/7 startup scenarios (the handler ran, status 3); without the flush, `zone-abort` and
`zone-rethrow` 5/13 (buffered lines missing); with the Express instance's `set()` zoned,
6/7; with `abortOnError: false` dropped from the IR, `zone-rethrow` 2/6; with
`run_microtasks()` not stopping once the zone ends the process, `zone-abort-plain` 3/4;
with the zone's exit catchable, `zone-abort` and `zone-abort-plain` 7/11. `einvoice-nest`
gave 22/28 with `array[i] = v` a no-op, 27/28 with `send(Buffer)` sent as JSON, and its
log scenario 0/1 with `response.statusCode` always 200. The refused forms of Swagger setup
and multer are asserted with their messages and locations in
`crates/nest-ultrafast-cli/tests/swagger_setup.rs` (9) and `tests/multer.rs` (10).
M16b: with the detected type's message changed, `sample-29-file-upload` gave 16/20 and
`multer` failed its six message cases; with `overrideMimeType` ignored as well, `multer`
gave 101/109. M17: with `Retry-After` renamed, `throttler-named` gave 9/19 and
`throttler-guard` 10/16 (failing cases); with NAT64 moved to 6.9.0, `throttler` 45/46; with
the providers walked before the controllers, `schedule` 14/17; with empty names turned into
UUIDs, 12/17; `schedule.mjs` failed `schedule-jobs` with a `waitForCompletion` tick no longer
skipped and with the logger context `Schedule`, and `schedule-shutdown` with the shutdown
not waiting for the running job. The refused forms are asserted with their messages and
locations in `crates/nest-ultrafast-cli/tests/throttler.rs` (6) and `tests/schedule.rs` (5).
M17b: with an interval not re-armed, clears and `refresh()` doing nothing, `ref`/`unref`
forced to true and no delay coercion, `timers` gave 3/9; with no exit on a timer's throw and
the async promise not watched, `schedule.mjs`'s timer scenarios 0/4; with the statement-form
bootstrap's re-check removed, a probe exited 0 where Node exits 1; with cron's release
switches ignored, `schedule-cron-442` failed `/cron/times`; with a deleted interval not
cleared, `schedule-dynamic` failed `/jobs/delete`; with `||` keeping an empty variable,
17/18; with cron's `[Cron] error` text changed, its `schedule.mjs` scenario 1/2; with a timer's
wait not truncated, `timers` failed `/timers/fractions` (10/11), and with every timer
competing instead of the first of each delay's list, `/timers/made-in-a-tick` (10/11). The
refused forms are asserted with their messages and locations in `tests/timers.rs` (8, two of
them with `@types/node` 26's declarations) and `tests/schedule.rs` (10 since M17b); without the
one-level walk of a value's type, the nested `Timeout` and `DateTime` refusals failed there,
and without luxon's `DateTime` recognised, the direct one.
All were reverted.

`node difftest/shutdown.mjs` checks `app.enableShutdownHooks()` on the bootstrap app:
for `SIGTERM`, `SIGINT` and `SIGHUP`, it starts real Nest and the candidate, reads the
init-hook log over HTTP, sends the signal, and compares the hook lines each prints
(`onModuleDestroy`, `beforeApplicationShutdown(signal)` and
`onApplicationShutdown(signal)` across two modules, including an async hook that waits)
and how the process ended: both are killed by the signal, which Nest re-raises after the
last hook. **3/3 matched.** Nest's own `[Nest]` logger lines are not compared. The
order is also a unit test (`di::tests::shutdown_hooks_run_in_nests_order_and_survive_a_throw`).
Since M23 it also compares what `shutdown-answers`, whose two hooks wait 1.5 seconds each,
answers from the signal on: 31 raw clients with a request in flight, or one sent during
either hook on a used, an unused or a new connection, for each kind of answer. Compared are
their bytes, whether their connection closed while the hooks ran (2 at the lockfile's
12.6.3, 24 at 12.7.6), which handlers ran, the hook lines and the end of the process.
**Negative control**: with `closesOnShutdown` fixed to `true`, 7 of 31 clients match at
12.6.3; fixed to `false`, 7 of 31 at 12.7.6.

`node difftest/wiring.mjs` checks the other half of M2: for each app in
`crates/nest-ultrafast-cli/tests/fixtures/wiring`, real Nest refuses to start and
`nest-ultrafast build` refuses to build, with the same message. **16/16 matched**
(missing provider, not exported, interface-typed dependency, provider cycle, module
cycle, unknown export, provider in `imports`, class used before its declaration; since
M4 an unknown string token, a token a dynamic module does not export, a factory's
unknown symbol, an unknown exported token, an unknown `@Inject()` property and an alias
of an unknown token; since M11 `JwtModule.registerAsync()` injecting `ConfigService`
without `imports: [ConfigModule]`, and an application factory whose second injected
class has no provider).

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
reversed (51/59: every multi-message 400 failed). For `serve-static`, `immutable` was
temporarily left out of `Cache-Control` (55/60: the five cases of the mounted assets
that `send` answered failed). For `cache-manager`, the interceptor's key was temporarily
`request.path` instead of `request.originalUrl` (19/60), and for `event-emitter` the
listeners of equal priority were temporarily registered in reverse discovery order
(20/30). At M9, for `config` (engine mode): an env file winning over the process
(72/76), dotenv keeping the quotes (67/76), `get` not splitting paths (64/76), and the
frontend dropping `registerAs()` names (66/76); for Observe, the runtime ignoring
`x-request-id` made `observe.mjs` 5/6, and the frontend dropping `instrument` 4/6. At
M10: `params-custom` 66/80 (a runtime change), 70/80 (the parameter order and `data`) and
74/80 (native code generation); `logs.mjs` 0/4, 0/4 and 1/4 with the logger dropping a
message's last line, never printing the time, or not counting Nest's startup lines;
`syntax` 54/68 with defaults applied to `null`, `switch` without fall through and
`for...of` over a snapshot; `module-scope`, while its cases grew, 18/19 (no numeric reverse
mapping), 19/25 (the VM skipping constructor bodies), 21/25 (static reads inlined) and
28/31 (`instanceof` without subclasses, a base's part after the subclass's fields); `exceptions` 48/62 (`finally` skipped after a `return` and `instanceof`
ignoring the class itself), 61/62 (an `HttpException` message ignoring a string response),
native 57/62 (`finally` unable to replace the completion), and `logs.mjs` 0/1 without its
stack mask; `req-res` 69/72 (`redirect` ignoring `Accept`), 67/72 (`res.send` never `304`),
native 65/72 (`res.status()` ignored); `swagger` 24/29 (`plainToInstance` defining no
fields), 25/29 (documented-only fields counted as validated), native 24/29 (code generation
dropping that). At M11: `jwt` 49/53 (at the time) with `TokenExpiredError` named
`JsonWebTokenError` and minutes read as seconds (`jwt #0: exp - iat: nest 300,
nest-ultrafast 5`), 63/65 with the prototype-name read refusing plain objects, and the app
failing to start with factories given `undefined` for class instances; `passport` 23/86
with the bearer scheme compared case-sensitively and the default `handleRequest` without
`!user`; `caught-errors` 70/71 with an error's name and message split at the last `": "`,
and `logs.mjs` 0/1 for it without the ` {` that opens an error's properties; the
`event-emitter` cases 33/38 in each mode on the runtime before `fda1342` (a rejected
string answered `instanceof Error` true); the `swagger` app failing to build (10
errors) with the frontend before `2856c65`. At M12: `stdlib-strings` 228/252 with the
`toFixed`/`toPrecision` tie rule changed, the final sigma off and `Math.round` as Rust's
`f64::round`; `stdlib-date` 190/313 (at the time) with local fields shifted by an hour,
fractions of a second rounded instead of cut and an invalid date's `toJSON` as
`"Invalid Date"`, and 314/317 without the serializer's copy of a `Date`;
`stdlib-collections` 338/387 with iteration over a snapshot, `-0` kept as a key, a finished
iterator not staying done and pattern holes not stepping the iterator; `stdlib-arrays`
637/670 with TimSort's gallop threshold 7 → 8, `toSorted` given the short-array shortcut,
`forEach` visiting removed indices, default sorts by code points and no space after `:`
under an indent; `stdlib-node` 869/895 with HMAC-SHA256 computed with SHA-224 and other
breaks. At M13 (engine mode): `orm-typeorm-basic` 26/27 with `Describe` of the statement
instead of the portal, with an empty parameter list sent through the extended protocol,
or without `SELECT version()` at startup (each only the statement log), 25/27 with `int8`
parsed as a number and 22/27 with `Date` parameters written with a `+01:00` offset;
`orm-typeorm-read` 48/49 with a `WHERE` without its outer parentheses, `ORDER BY` never
through the selection alias or `COUNT(*)` for `COUNT(1)` (the statement log), 45/49 with
`date` columns not read as strings and 48/49 with an entity built from a row whose
selected values are all null; `orm-typeorm-write` 38/39 with one id as `IN` under 1.x,
booleans written as `true`/`false`, JSON always changed or `BEGIN` for `START
TRANSACTION` (the statement log), 34/39 with nullable columns not set to `null` and 32/39
without the default columns in `RETURNING`; `orm-typeorm-migrate` 5/6 with `BEGIN`;
`orm-typeorm-qb` 49/50 without the primary key in the order of paginated joins, and a
failed statement log with `lazyCount` never skipping the count, a repeated parameter
given a new number, `ON CONFLICT DO NOTHING` without its trailing space and 0.3.x's
column order under 1.x, and a failed response with a partial select hydrating every
column. At M14 (engine mode): `orm-prisma-read` 8/36 with the SQL placeholders numbered
from 2, 35/36 with a `Date` parameter written with a `T` (the statement log), 15/36 with
a result's fields in reverse order and 35/36 with the literal query compiled instead of the
parameterized one (the statement log, on `ILIKE $1` against `ILIKE ('%' || $1 || '%')`),
and every Prisma site a located `NU0010` with the generated client's `clientVersion` set to
7.10.2; `orm-prisma-relations` 61/62 with `", "` between a tuple's values or a join's
children run one after the other instead of at once (the statement log), 60/62 with a
`Uint8Array` serialized as an array and 59/62 with `groupBy`'s keys before the aggregates;
`orm-prisma-write` 52/56 without the client's internal transaction, 52/56 with the cuid
counter starting at 1, 52/55 (at the time) with `modelName` first in P2002's `meta`, 54/55
(at the time) with a raw numeric as a number and 50/56 with `createMany`'s rows rendered
without their item prefix; `orm-prisma-tx` 21/27 with `COMMIT` instead of `ROLLBACK` after a
throw, 22/27 without the timeout timer, 23/27 with a late start's P2028 `meta` left
`undefined`, 26/27 with `SET TRANSACTION` before `BEGIN` or the isolation level written as
the client names it, and at least 13 failures, in each mode, with a function value that
ignores its arguments. At M15: `bootstrap-code` 0/14 with `enableCors()` not mounted
and 0/14 with `credentials` off (`access-control-allow-credentials: nest "true",
nest-ultrafast (absent)`), and `startup.mjs` 5/7 for it without the `.then()` handler;
`express-settings` 0/47 with `x-powered-by` ignored, 39/47 and `express-defaults` 11/13
(at the time) with `rawBody` dropped, `express-defaults` 12/13 (at the time) with the
`trust proxy` hop count off by one and 15/16 with Nest's JSON parser not skipped by name
(a case added after the first try passed 13/13); `startup.mjs` 0/5 for the application's
logger with `InstanceLoader`'s text changed and a controller's line without the prefix;
`middleware` 26/36 (at the time) with falsy `j:` cookies parsed, helmet's removals
ignored and the mount path not stripped, and `tests/cookie_parser.rs` failing with the
`__proto__` cookie no longer skipped. All changes were reverted afterwards.

## Startup: `main.ts`

`run.mjs` starts each server and then only sends requests; what the bootstrap does
before and right after it listens is checked by `node difftest/startup.mjs` (since
0.3.0; `--native` for the native build, app names to run some, `--show` to print
what each scenario wrote). Each of its **116 scenarios** (108 before M23, 93 before M19) starts real Nest
(`node dist/main.js`) and the binary of a difftest app one after the other on the same
port, with the scenario's variables, and compares:

- whether it listens, and on which host (`0.0.0.0`, `127.0.0.1`, `::1`, `localhost`,
  `::`), or, when the start fails, the exit status;
- what it wrote to stdout: the lifecycle hooks' and the bootstrap's `console.log` lines,
  `await app.getUrl()` included, and the `.catch()` handler's;
- what it wrote to stderr besides the logger lines: `console.error`/`console.warn` lines,
  the `.catch()` handler's included, without the binary's own `nest-ultrafast: ...` lines
  (where it listens, why a start failed) and Node's report of an unhandled rejection (the
  throw site, the stack, `Node.js v<version>`), both
  [known differences](diagnostics.md#known-differences);
- the application's `Logger` lines, in the bootstrap and in its `.catch()` handler. Real
  Nest writes `[Nest] <pid>  - <date>     LOG [Context] message`, `VERBOSE`, `DEBUG`,
  `LOG` and `WARN` on stdout and `ERROR` and `FATAL` on stderr (`FATAL` on stdout below
  `@nestjs/common` 12.1.1, read from the app's installed release since M18; `logs.mjs`
  does the same); the binary writes `nest-ultrafast: LOG [Context] message`, all on
  stderr. Both are reduced to `LOG [Context] message` and grouped the way Nest's streams
  split them, each group in the order written. Nest's own startup contexts (`NestFactory`, `InstanceLoader`,
  `RoutesResolver`, `RouterExplorer`, `NestApplication`, `ExceptionHandler`), which the
  binary does not print ([known differences](diagnostics.md#known-differences)), are left
  out, and so are the V8 frames (`    at ` lines) that follow such an entry on stderr
  (since M11: Nest's `ExceptionHandler` entry of a start that fails while the instances
  are created prints the error's stack; the binary has no JavaScript frames), since M19
  every V8 frame on stderr (Nest's `Logger.error(reason, reason.stack)` of a shutdown
  hook that threw prints the error with its frames and then its stack).

A scenario may also name a line of the binary's own in `own`: it is not compared with
Node, but the run fails unless the binary wrote it (the passport scenario with an empty
`secretOrKey` checks `nest-ultrafast: creating JwtStrategy threw TypeError: JwtStrategy
requires a secret or key`).

The scenarios, per app: `bootstrap-config` 10 (variables, `BIND_HOST ::1`,
`NEST_LOG_LEVEL` set to `warn`, `>=debug` or an invalid value, a hook that throws (the
buffer flushed, then the `.catch()` lines, exit 4), `getOrThrow` throwing before
`listen()`, `PORT` not a number, the port taken), `cors-default` 9 (the hosts, a host that
does not resolve, a hook that throws, the port taken, a throw after `listen()`, the
handler's `console.error` and `console.log` lines),
`bootstrap-forms` 7 (`const`s from the environment, a hook that throws, `PORT` not a
number or out of range, the port taken), `bootstrap-imported` 5, `cors-continue` 5,
`cors-options` 5 (`process.exitCode = 2` then `process.exit()`, a handler line of a
`const` of the environment), `bootstrap-logger` 4,
`bootstrap-quiet` 2 (`logger: false` with `bufferLogs`, `useLogger()` and `flushLogs()`)
`cors-fixed` 2 (no handler: Node's unhandled rejection, status 1) and, since M11,
`passport` 2 (the strategies register at startup; an empty `secretOrKey` makes
passport-jwt's constructor throw, and the start fails with status 1), and, since 0.9.0
(M15), `bootstrap-code` 7 (a `Logger` before `NestFactory.create()`, the listen callback
before the code after `await app.listen()` and the `.then()` handler, a call before
`bootstrap()`, `createApp()` throwing into a `catch` that rethrows (status 1), a hook
throwing inside `listen()`, a throw after `listen()`, `Number.parseInt(PORT)` giving `NaN`,
the port taken), `bootstrap-app-logger` 4 (`bufferLogs` replaying Nest's own lines into the
application's logger at `init()`, levels set later through its `setLogLevels()`, the
logger throwing for a replayed `RouterExplorer` line so that `listen()` rejects with its
error, the logger throwing after `listen()`), `bootstrap-app-logger-routes` 1 (Nest's
`RoutesResolver`/`RouterExplorer` lines with the prefix, then `NestApplication`'s),
`express-settings` 3 and `express-defaults` 1 (the layer mounts quietly; a `trust proxy`
address proxy-addr refuses and a `limit` bytes cannot read end the start with status 1; a
setting in a branch), and `middleware` 1 (`app.use()` of functions, helmet and
cookie-parser mount with nothing written), and, since 0.10.0 (M16),
Nest's ExceptionsZone: `zone-abort` 7 (a constructor or a factory throwing in `create()`,
`app.set('trust proxy', ...)` and `useBodyParser()` with values Express refuses: status 1,
the buffered lines flushed, neither the `catch` around `create()` nor the `.catch()`
handler run; the Express instance's `set()`, outside the zone, rejects into the handler;
`text({ limit })` evaluated before `app.use()`; the start that succeeds), `zone-rethrow` 6
(the same under `abortOnError: false`: the buffer flushed, the `catch` gets the error and
rethrows into the handler), `zone-abort-plain` 4 (no buffer, `void bootstrap()`; a `finally`
and code waiting on a microtask do not run once the zone ends the process),
`zone-rethrow-plain` 5 (the same scenarios without a buffer or a handler) and `zone-load`
3 (the start that succeeds; a throw while the files load: status 1 although a handler is
attached; a rejected `create()`: the handler runs, status 3). With the application's own logger, what it
prints is the application's output and is compared as written. **93/93 matched** in
engine mode and with `--native` (at `a68bfa5`, macOS arm64, Node.js 26.15.0; the 22
`zone-*` scenarios of M16's first slice and the 68 before them also under Node.js 22.24.0).

Since 0.16.0 (M19), a scenario may say `exits`: the app is a standalone application
context (`NestFactory.createApplicationContext()`) that listens to nothing and ends by
itself, so the check waits for both exits and compares their status with the rest.
`sample-18-context` 1 (the official sample, unchanged), `context` 12 (`get()` by class and
by string token, `select()` of a module class and of a dynamic module's `const`, `{ strict:
true }`, `resolve()`, `init()` again, the five lifecycle hooks in Nest's order, `close()`
once and twice, a timer after it and an `unref()`'d one; `MISSING` makes an unknown token,
class, module or strict miss throw inside the zone on the root context (status 1) or
outside it on a selected one; `FAIL_INIT` and `FAIL_HOOK` make `onModuleInit` and each
shutdown hook throw or reject) and `context-rethrow` 2 (`abortOnError: false` with
`bufferLogs`: `useLogger()` flushes, Nest's errors are caught with their text; a failed
`init()` flushes the buffer to the handler, status 3). `compareExits()` runs one such
scenario for corpus/run.mjs (`"exits": true` cases). M23 added 8, of `fastify-edge` and
`fastify-prefix`: the listening address, bad and taken ports, a host and the callback of
`listen()`. **116/116 matched** in engine mode and with `--native` at `795de70`; the 15 context scenarios also at `@nestjs/core` 12.0.1
(12.0.0's JavaScript) and 12.7.6 in both modes (a scratch probe).

**Negative controls** (each reverted): with the global prefix's conditional inverted,
`bootstrap-imported` gave 1/6; with `Vary` dropped for a fixed origin, `cors-fixed` 1/16;
with the exit status after `listen()` forced to 1, `startup.mjs` 30/31 (at the time);
before the 204 `Content-Length` fix, 6 preflight cases per CORS app failed; before the
`useLogger()` flush was fixed, `bootstrap-quiet` failed 2/2; with the frontend of
`e64f073`, which read the `.catch()` handler's `console.error`/`console.warn` lines and
dropped them, `cors-options` and `cors-continue` gave 3/9 (each failed start missed the
handler's stderr line).

## Logger lines

`run.mjs` compares responses; the application's `Logger` lines go to the log.
`node difftest/logs.mjs` (M10; `--native` for the native build, `--show` to print what
each scenario wrote) starts real Nest and the binary of a difftest app, sends both the
requests of `difftest/cases/<app>.json` one after another, and compares, request by
request, the lines of `new Logger(context)` fields of providers and controllers, of the
static `Logger` and of Nest's `ExceptionsHandler`, with the lines that continue them. Both
sides are reduced to `LEVEL [Context] message` (pid and date dropped), stdout's levels
before stderr's within a request; Nest's own startup contexts and the binary's own lines
are left out. A `{ timestamp: true }` logger's ` +<ms>ms` is masked to ` +<n>ms`: whether it
is there is compared, its number is not. One thing more is masked, explicitly: V8's stack
frames (`    at ...` lines), which a binary does not have
([known differences](diagnostics.md#known-differences)). At M10 that was only the frames
after an `ExceptionsHandler` line for an error that is no `HttpException`; since M11 it is
every run of frame lines in every record, since the application's own `Logger` and
`console` lines may print a caught error (`logger.error('failed', e)`,
`logger.error(msg, e.stack)`, `console.error(e)`). The error's first line, any further
lines of its message and the properties `util.inspect` lists after the frames are still
compared. `util.inspect` ends the last frame with the ` {` that opens those properties;
the mask keeps that ` {` at the end of the line before the frames, where the binary
writes it.

Eleven scenarios, **11/11 matched** in both modes (at `a68bfa5`; the ten before M16 also under Node.js 22.24.0): `logger-providers` with every
level, with `NEST_LOG_LEVEL=warn` (no startup line, so the first timed line has no time),
`>=debug` and `error,log`, `exceptions` (errors logged in `catch` blocks, and the
`ExceptionsHandler` lines of errors that are no `HttpException`) and, since M11,
`caught-errors` (129 lines in 72 groups: caught errors printed by `Logger` and `console`)
and `event-emitter` (49 lines in 43 groups: the `ERROR [Event]` lines of `@OnEvent`
listeners that throw, as `@nestjs/event-emitter` logs them) and `passport` (the
`ERROR [ExceptionsHandler]` lines of errors jsonwebtoken and passport-local throw past
their callbacks: 15 lines), and, since 0.9.0 (M15), `bootstrap-app-logger` (the
application's own logger with `bufferLogs`: Nest's lines and every `Logger` line, at
startup and per request, go to its methods, which print them in the application's own
form) and `middleware` (a `Logger` line inside a middleware, the `ExceptionsHandler` line
of `next(new Error())`, and `ExpressAdapter`'s warning when middleware set a
`Content-Type` before Nest's JSON reply), and, since M16, `einvoice-nest` (e-invoice-eu's
`LoggingInterceptor` lines over multipart and JSON requests; its `- <n>ms` timing and the
startup URL's port are masked, each mask counted in the output). An unbuffered application's own-logger startup
output is compared by `startup.mjs`, line by line, not here: `logs.mjs` appends a line it
cannot read as a Nest record to the previous record.

One more record is masked, and counted: where an `@OnEvent` listener threw an error whose
text the binary does not reproduce (V8's `TypeError`), the binary writes its own line
saying so instead of Nest's `ERROR [Event]` record; that line stands for the record, and
Node's record at the same place is compared as `ERROR [Event] <text not reproduced>`: that
it is there, where, and at which level and context, not its text
([known differences](diagnostics.md#known-differences)). The `event-emitter` scenario masks
21 such records.

## Observe's log lines

`@nestjs/observe` changes no response while it is unconnected; what it adds is in the
log, which `run.mjs` does not compare. `node difftest/observe.mjs` (and `--native`)
does, in six scenarios, **6/6 matched** in both modes:

- the `nest-new` app, plain and with `NODE_ENV=production`: Observe's startup notice
  (`LOG`, then the deployment `WARN`), against real Nest;
- the `observe` app without `instrument`: 35 log lines over a run of requests, the
  `OperationTraceRegistry` "produced no spans" error of each routed request (with its
  help text the first time), the `ExceptionsHandler` error of a 500, and the
  `   Trace ID: <id>` each line ends with: an `x-request-id` of 128 characters is the
  id, one of 129 is not, and a timer keeps the request's id;
- three startup refusals, the binary alone: `OBSERVE_APP_KEY` and
  `OBSERVE_APP_SECRET` set to keys, `OBSERVE_ENDPOINT` set, and `OBSERVE_APP_KEY` read
  through `||`. Each must stop the binary, naming the variable, where real Nest would
  connect.

Real Nest writes `[Nest] <pid>  - <date>   LEVEL [Context] message`, `LOG` and `WARN`
on stdout and `ERROR` on stderr with a stack under an exception; the binary writes
`nest-ultrafast: LEVEL [Context] message` on stderr, without the stack. Both are reduced
to `LEVEL [Context] message` (and the help lines) before they are compared. A trace id
that is a random UUIDv7 is masked as `<uuid N>`, numbered by first appearance, so the
same id must appear in the same places; one taken from `x-request-id` is compared as it
is.

## Raw connections: `difftest/wire.mjs`

`run.mjs` sends whole requests through an HTTP client. `wire.mjs` sends the bytes of
`difftest/wire-rows.mjs` over TCP, step by step, to three applications: `wire-express`
(Nest's default parsers, `rawBody`, a text parser with its own limit, middleware that
answers before them, multer), `wire-mounted` (`bodyParser: false` and one JSON parser under
a path) and `wire-fastify`. After every step it waits until the server is quiet and notes
what arrived: nothing came for 250 ms, and then the server answered a request on another
connection, so that one the machine gave no time is waited for. Compared per row: the bytes of every step, when the connection was closed, and
which handlers ran with which body. So the rows tell an answer given from the head from one
that waits for the body, and see a handler that runs for a body that broke off. Clients
also close their side right behind a request and reset the connection in each phase of one.
After each group of rows the binary must have closed every socket. Then both servers get
clients that are hard on them, and must still answer: more connections than `ulimit -n 64`
leaves descriptors for (without using the CPU meanwhile), uploads and connections that are
reset one after another, and, with shutdown hooks, a `SIGTERM` after a reset upload.

`node difftest/wire.mjs [--native] [app...] [--only=text] [--show]`; `--oracle` prints what
Node answers and builds nothing else. Last, per application, the binary gets four bodies of
64 MiB that no parser may keep, and its memory may grow by 32 MiB at most.

**1,229/1,229 rows as expected** in both modes, under Node.js 22.24.0 and 26.15.0 (at
`01c6a6b`): `wire-express` 556, `wire-mounted` 226, `wire-fastify` 447; 16 of them are pinned
[known differences](diagnostics.md#known-differences).

## WebSockets: `difftest/ws.mjs`

`ws.mjs` drives gateways (M24) over raw TCP. It sends the bytes of `difftest/ws-rows.mjs`
to real Nest and to the binary, and compares, step by step, every byte each client gets,
when its connection ends, and what the application prints. Several messages go in one
packet on purpose: the order of the replies then shows how many microtasks each handler
takes. The startup lines are one more row per app. The apps:

- `sample-16-gateways-ws`: Nest's official sample, unchanged;
- `ws-paths`: gateways on the application's port, on their own ports and under paths;
- `ws-pipeline`: every kind of reply, error, guard, pipe, interceptor and filter, and the
  queue of 1,000 messages;
- `ws-logger`: the application's own logger;
- `ws-shutdown`: clients while the application starts and after a real `SIGTERM`;
- `ws-forms`: forms of ordinary applications: clients typed `any`, properties set on
  them, a base class, `useClass`, options of the adapter, `exceptionFactory`; and values of
  another type than the code says, given to `from()`, `interval()`, `timer()`, `take()` and
  `client.send()`; listeners on a client in their order with Nest's, the heartbeat of ws's
  README, handlers of a base class, `@OnEvent()` and `@Cron()` on a gateway.

`node difftest/ws.mjs [--native] [app...] [--only=text] [--show] [--shake]`. `--shake` takes
the rows in a random order with a random pause in front of each. `--oracle-only` runs
real Nest against itself, and `--controls` breaks real Nest in one way at a time and
requires exactly the named rows to turn red. Two rows run only from Node.js 26 on, and in
rows with requests in front of an upgrade the answers to those requests are not compared
([known differences](diagnostics.md#known-differences)).

## Socket.IO: `difftest/io.mjs`

`io.mjs` drives gateways on Nest's default adapter (M24) with clients of three kinds
(`difftest/io-rows.mjs`): a raw WebSocket, whose messages of one step go in one write; a
client that only polls; and the real `socket.io-client`. It compares every packet each
client gets, in order, with what the application prints. Ids are written as the client they
belong to; heartbeats are answered and left out. The bytes of the protocol itself are
compared in `crates/nest-ultrafast-runtime/tests/socketio.rs`. The apps:

- `sample-02-gateways`: Nest's official sample, unchanged but for its port;
- `io-chat`: an ordinary chat: a namespace, rooms, a name in the handshake, pushes from a
  service, CORS from the environment, acknowledgements in both directions;
- `io-pipeline`: every kind of reply, error, guard, pipe, interceptor, filter and hook;
- `io-forms`: forms of ordinary applications: properties set on a client, a base class, global
  enhancers, the ways to reach clients through maps, sets and rooms, a rejected
  `afterInit()`;
- `io-more`: `@SkipThrottle()` on a gateway beside a global `ThrottlerGuard`, an interceptor
  written for HTTP, `BaseWsExceptionFilter` by itself, exception classes of its own, a filter
  that acknowledges, `client.request`, `client.conn`, `allSockets()`, `emit(event, ...list)`,
  middleware (`use()`) and listeners on a client;
- `io-paths`: paths, a port of its own, options, the bound on messages handled at a time;
- `io-shutdown`, `io-shutdown-force`: clients while the application starts and after a real
  `SIGTERM`, without and with `forceCloseConnections`.

The options are those of `ws.mjs`; both start servers and wait for them with
`difftest/gateway-server.mjs`, and leave out cron's `[Cron] Missed execution deadline`
warnings, as `schedule.mjs` does. `--controls` changes one thing in a copy of the
application's compiled code (an acknowledgement lost, a room not left, an exception for
another client, two emits swapped, ...) and requires exactly the named rows to turn red.

## Scheduled jobs: `difftest/schedule.mjs`

Jobs of `@nestjs/schedule` write lines on their own clock, and the official sample
`27-scheduling` has no route at all, so `run.mjs` cannot compare them (M17, owner
decision: the sample counts as matching when this comparison is equal in both modes).
`node difftest/schedule.mjs [--native] [app...] [--runs n] [--show]` starts real Nest and
the binary of an app at the same wall-clock instant (aligned to `.100` of a second, or of
a given second of the minute), lets both run, ends both at the same instant, and compares
what each wrote. Cron jobs fire on the wall clock, so both sides' ticks fall in the same
seconds; timeouts and intervals count from each side's own bootstrap. The window ends
where no job event can fall near its edge on either side: at least 120 ms away from every
offset at which cron-driven lines are written, and outside `[spawn + d - 100, ready + d +
150]` for every timer offset `d`.

Records are normalized as in `logs.mjs` (`LEVEL [Context] message`; pid, date and
` +<n>ms` dropped; V8's frames masked; Nest's own startup contexts and the binary's own
lines left out) and compared in two sequences, stdout (`LOG`, `DEBUG`, `VERBOSE`, `WARN`,
`console.log`) and stderr (`ERROR`, `FATAL`), per logger context where a scenario says
`byContext` (jobs of different contexts that write in the same instant need no order).
Left out, and counted: cron's `[Cron] Missed execution deadline` warnings (a late timer is
the machine's load, not behaviour: [known differences](diagnostics.md#known-differences)),
and the text of an `ERROR [Scheduler]` record where the binary says that the error's text is
not reproduced (a `TypeError` V8 raises). Each scenario has a least number of compared
records, so an empty comparison cannot pass; a scenario with a signal also compares how
each process ended. A scenario in `ends` mode (M17b) waits for both processes to exit and
compares their status and signal and their stderr, Node's `<file>:<line>`, source line,
caret, frame lines and `Node.js v<version>` line left out and `(node:<pid>)` masked.
**9/9 matched** in both modes (at `d20265c`, Node.js 26.15.0; the M17 three in M17 b3 also
three runs of each and under Node.js 22.24.0, the four timer ones under 22.24.0 in engine mode):

- `sample-27-scheduling`: nestjs/nest's `27-scheduling`, unchanged except
  `listen(process.env.PORT ?? 3000)` and `node` in the tsconfig's `types`, started at
  second 41 so that its `@Cron('45 * * * * *')` fires inside the window, with its
  `@Timeout(5000)` and `@Interval(10000)` `DEBUG` lines;
- `schedule-jobs`: job errors (an `Error`, an `HttpException` after an `await`, an
  interval's tick, a V8 `TypeError` whose text is not reproduced), overlapping and skipped
  `waitForCompletion` cron ticks, a disabled job;
- `schedule-shutdown`: `SIGTERM` in the middle of a `waitForCompletion` tick (the job ends
  before `onApplicationShutdown`), and `intervals: false`, which mounts no interval;
- `schedule-dynamic` (M17b, `DYNAMIC_MODE=errors`): jobs made at run time whose `onTick`
  throws (synchronously, an `HttpException` after an `await`, after a `waitForCompletion`
  wait): cron's own `[Cron] error in callback` records, frames masked, never Nest's logger;
- `schedule-dynamic` (M17b, `DYNAMIC_MODE=shutdown`): `SIGTERM`, where the registry's
  run-time jobs, intervals and timeouts stop before `onApplicationShutdown` and a job never
  added keeps running;
- `timers` (M17b, `TIMERS_CRASH`, `ends` mode): a timer callback that throws an `Error`
  (exit 1 at once, no later timer runs), an `async` one that rejects after an `await` (exit 1
  once its microtasks ran), an interval that throws an `HttpException` (its properties
  printed), and a `TimeoutOverflowWarning` followed by a throw.

## Shared code and the corpus

The start, request and comparison logic lives in `difftest/lib.mjs`
(`buildOracle`, `runCases`, `compare`). `difftest/run.mjs` and the corpus runner
`corpus/run.mjs` both use it, so a corpus app is compared by exactly the rules above.
`runCases` has one extra mode for the corpus: with a fixed `port` (nestjs/nest samples
mostly call `app.listen(3000)` and ignore `PORT`), the oracle runs alone on that port and
answers every case, then the candidate does, and the responses are compared afterwards.
The difftest apps keep the default mode, both servers at once on free ports. A corpus
case may carry a `mask` as above. See [corpus/README.md](../corpus/README.md) for the
corpus.

The **real-app corpus** ([corpus/real/README.md](../corpus/real/README.md)) uses none of
this: 42 NestJS applications from GitHub, pinned by commit and fetched into a cache
outside the repository (since M15 `~/.cache/nest-ultrafast/corpus-real`, or
`NEST_ULTRAFAST_REAL_CACHE`, `XDG_CACHE_HOME`, `run.mjs --cache <dir>`; it was the
gitignored `corpus/.cache/real` before, where packages the difftest apps hoisted to the
repository's `node_modules` changed other apps' TypeScript results), are installed and
checked with `nest-ultrafast check --json` (Nest 12 apps as they are, Nest 11 apps with only their `@nestjs/*` versions
bumped to Nest 12, marked `upgraded`), and built where the check passes. It has no cases:
only 3 of the 42 start without a database or Redis, and none of the 42 builds yet (0 of
42, measured again at `795de70` in M23; 40 stop with located diagnostics, 24 of them in
their modules, and two cannot be installed). An app
whose real Nest dies without its database cannot match, so a real app would get cases
only once it builds and starts without external services.

## CI

`.github/workflows/ci.yml` runs on every push to `main` and every pull request, on
`ubuntu-latest` with stable Rust and Node.js 22 (the `engines` minimum in
`package.json`), in six jobs (the npm package job also on `macos-26`).

A `changes` job runs first: `scripts/ci/changes.mjs` diffs the commit against the last
commit where the workflow passed on the branch (a pull request: its merge base). The
previous commit is not enough, because a newer push replaces a run still waiting in the
concurrency queue and that commit is then never tested; against the last green commit,
an untested code change stays in the diff until a run passes with it. When every changed
path is documentation (Markdown other than `npm/platform/README.md` and
`corpus/real/README.md`, which code reads; `site/`, `docs/`, `bench/results/`,
`pages.yml`), the six jobs are skipped and the run still passes, so the release gate
finds a green run on every commit. The same job checks that `README.md` stays under the
65,536 characters npm shows. `nest-new.yml` uses the script the same way; its daily run
and every `workflow_dispatch` run everything.

**`tests, rustfmt, clippy, native-mode difftest`** (`check`), native mode next to the
tests, in the job that caches each difftest app's generated cargo project:

1. `npm ci`
2. `cargo fmt --all -- --check`
3. `cargo clippy --workspace --all-targets --locked -- -D warnings`
4. `cargo check -p nest-ultrafast-runtime --no-default-features --all-targets --locked`:
   the runtime without its `prisma`, `file-type` and `schedule` features, as `--native`
   compiles it for an app that does not use Prisma (since M14), a byte-reading
   `FileTypeValidator` (since M16b) or `@nestjs/schedule` (since M17).
5. `cargo test --workspace --locked`
6. `node --test corpus/real/test.mjs`: the real-app corpus harness's own tests and
   negative controls, on copies of `difftest/apps/hello-world`, with no network (the 42
   real apps themselves are not run in CI: they need the network and about 47 GB of
   disk, more than a GitHub runner has).
7. `node --test difftest/jwt.test.mjs`: the [JWT comparison](#json-web-tokens) and its
   negative controls (since M11).
8. `node difftest/run.mjs --native`: real NestJS against the native build; any mismatch
   exits 1 and fails the job.
9. `node difftest/wiring.mjs --native`
10. `node difftest/shutdown.mjs --native`
11. `node difftest/observe.mjs --native`
12. `node difftest/startup.mjs --native`: the `main.ts` startup scenarios
    ([above](#startup-maints)).
13. `node difftest/logs.mjs --native`: the application's `Logger` lines
    ([above](#logger-lines)).
14. `node difftest/schedule.mjs --native`: the lines of `@nestjs/schedule`'s jobs (since
    M17, [above](#scheduled-jobs-difftestschedulemjs)).
15. `node difftest/wire.mjs --native`: the bytes of connections (since M23,
    [above](#raw-connections-difftestwiremjs)).
16. `node difftest/ws.mjs --native`: WebSocket gateways (since M24,
    [above](#websockets-difftestwsmjs)).
17. `node difftest/io.mjs --native`: gateways on Socket.IO (since M24,
    [above](#socketio-difftestiomjs)).

**`difftest (engine mode, the default)`** (`difftest`): it builds the release engine and
the CLI, runs the engine without a program and requires exit 1 with the "without an
application" message, then runs `node difftest/run.mjs`, `node difftest/wiring.mjs`,
`node difftest/shutdown.mjs`, `node difftest/observe.mjs`, `node difftest/startup.mjs`,
`node difftest/logs.mjs`, `node difftest/schedule.mjs`, `node difftest/wire.mjs`, `node difftest/ws.mjs` and
`node difftest/io.mjs` with no flag. Every app with
a cases file runs, so a new app is guarded without touching the workflow. On failure it prints, per app, what `dist/app`
is, its payload trailer and what it does when started alone.

**`corpus parity (matching apps, engine and native mode)`** (`corpus`), the corpus
parity guard:

1. A `node` step reads the committed `corpus/results.json` and lists, per mode, the apps
   whose status in that mode is `matches` (since M5, in both modes: `01-cats-app`,
   `20-cache`, `21-serializer`, `24-serve-static`, `25-dynamic-modules`,
   `30-event-emitter`), and fails if a mode has none. Re-recording an app as matching
   puts it under the guard without touching the workflow.
2. `npm ci` (TypeScript for the frontend).
3. `rm -f corpus/results.json`, then `node corpus/run.mjs --app <app> ...` for the union
   of both lists, which builds and compares each app in engine mode (the runner builds
   the release engine first) and then with `--native`. Deleting the committed file first
   means a stale `matches` cannot pass: the status the next step reads was written by
   this run. The runner exits 0 whatever the status is.
4. A `node` step reads the fresh `corpus/results.json` and fails the job unless every
   listed app has, in each mode it was listed for, status `matches`, a positive integer
   `cases.total`, and `cases.matched === cases.total`. On failure it prints the app's
   result entry for that mode.

Caches: `corpus/.cache/nest` (the sparse nestjs/nest checkout and each sample's
installed `node_modules`) under a key of the OS, Node 22, the hash of `apps.toml` and
the list of guarded apps, so it changes exactly when the pinned commit or the guarded
apps do; the samples' generated Rust projects are excluded there: their native builds
share one cargo target directory, `.native-target` (`NEST_ULTRAFAST_CARGO_TARGET_DIR`, as
in `check`), cached with `target/` by `Swatinem/rust-cache`. The actions run on Node 24 (`checkout@v7`,
`setup-node@v7`, `cache@v6`). A sample installed fresh resolves its dependencies'
ranges again; a version outside the supported range (for example a new `mime-db`, one
of the two exact pins, or a next major) then fails the app's build with `NU0010`, and
the guard with it ([version policy](architecture.md#version-policy)). `20-cache` waits 3 s on each miss of its delayed
handler (five of its cases), about 15 s per run on each side.

**`rust-version (1.89)`** (`msrv`) runs `cargo check --workspace --all-targets --locked`
and `cargo check -p nest-ultrafast-runtime --no-default-features --all-targets --locked`
on Rust 1.89, the `rust-version` in `Cargo.toml` (1.88 until M14: Prisma's query compiler
needs 1.89). Cargo's target directories are cached:
`target/` and `.native-target`, the one directory every native build of a difftest app
shares in `check` (`NEST_ULTRAFAST_CARGO_TARGET_DIR`, so the runtime compiles once per
feature set, not once per app).

**`npm install, build and serve without Rust (<platform>)`** (`package`), on
`ubuntu-latest` (`linux-x64-gnu`) and `macos-26` (`darwin-arm64`): `node --test
npm/test/launcher.test.mjs`, a release build of the CLI and the engine,
`scripts/release/stage.sh`, `scripts/npm/pack.mjs --platforms <platform>`, then
`scripts/release/e2e.sh`. That script publishes the packed tarballs to a throwaway local
registry, installs them into a fresh copy of `hello-world` with `npm i -D
nest-ultrafast`, requires that npm installed only this platform's package, builds with
every directory holding `cargo` or `rustc` removed from `PATH` (on macOS also
`codesign -v`), and replays all of `difftest/cases/hello-world.json` against the binary
and against real NestJS (`scripts/release/compare.mjs`, over `node:http`, because `fetch`
adds `Cache-Control: no-cache` to conditional requests).

**`examples/docker (linux-x64-musl)`** (`docker`) builds the `x86_64-unknown-linux-musl`
CLI and engine, packs `linux-x64-musl`, and runs `scripts/release/docker-e2e.sh`:
[`examples/docker/Dockerfile`](../examples/docker/Dockerfile) with the packed tarballs,
then the image is started and must give real NestJS's answers to `GET /` and `GET /nope`.
The release workflow
runs `e2e.sh` on the macOS and glibc platforms and `docker-e2e.sh` on the two musl ones
before it publishes ([releasing.md](releasing.md)).

**The `nest new` workflow** (`.github/workflows/nest-new.yml`, one job on
`ubuntu-latest`, Node.js 24: the npm 10 that comes with Node.js 22 failed to install the
scaffold on CI, `Cannot read properties of null (reading 'edgesOut')`) runs on every push to `main`, every pull request, daily at
03:23 UTC and by hand. After `npm ci` it runs `node scripts/ci/nest-new.mjs --cli 12
--mode both`, which builds the CLI and the release engine, scaffolds a fresh app with
`npx -y @nestjs/cli@12 new` (the newest 12.x, and whatever its dependencies resolve to
that day, printed), fails if the scaffold no longer wires `@nestjs/observe`, requires
`nest-ultrafast check` to pass, builds real Nest with `nest build`, and then, in each
mode, builds the binary and replays `difftest/cases/nest-new.json` against both with
`runCases`, and compares Observe's startup notice, plain and with
`NODE_ENV=production`. It uses free ports only. Nothing is pinned, so a release of
`@nestjs/cli`, its schematics or `@nestjs/observe` that changes the default app fails it
even without a push here; that is what the daily run is for. Locally (macOS arm64, cli
12.0.15, `@nestjs/observe` 0.3.30) it gave 18/18 cases and the notice in both modes.

**The drift workflow** ([`.github/workflows/drift.yml`](../.github/workflows/drift.yml),
two jobs on `ubuntu-latest`, Node.js 24.24.0, stable Rust, 90 minutes at most each) runs daily at
04:47 UTC, by hand, and on a push to `main` that changes `frontend/lib/versions.mjs`,
`frontend/lib/packages/**`, the script or the workflow. It is what makes the tested
ranges of the [version policy](architecture.md#version-policy) safe: the committed
lockfile installs the tested versions, so without it no CI job would ever see a newer
one. After `npm ci` (only so the script can import the frontend's registries), it runs
`node scripts/ci/drift.mjs --in-place --mode both`
([`scripts/ci/drift.mjs`](../scripts/ci/drift.mjs)):

1. It reads every range from the registries at run time (`NEST_CORE`,
   `VALIDATION_PIPE`, `CLASS_SERIALIZER` and, since M16b, `FILE_TYPE_VALIDATOR` of
   `frontend/lib/versions.mjs`, and each
   entry of `PACKAGES` with its `runtime`), so a new package or range is covered without
   touching the script. Each single range becomes a root npm `override` (and the same spec on
   the difftest apps' direct dependencies, as npm requires); the overrides also win over
   exact pins inside packages (`@nestjs/config` pins dotenv and es-toolkit,
   `@nestjs/platform-express` pins express). The exact pins (`mime-types`, `mime-db`,
   `file-type`) get no override, so a new `mime-db`, or a `@nestjs/common` that brings
   another file-type, reaches the install and fails the check. Nor does a list of exact
   releases (since M17b, cron's 4.4.0, 4.4.1 and 4.4.2): the root's own dependency on a
   package a checked package pins to one release of such a list is set to the release the
   newest in-range pinning package depends on (`paired()`: `npm view
   @nestjs/schedule@<range> version`, then its `dependencies.cron`, 4.4.0 today), which is
   what npm pairs for an application, and a `--pin` of that package rewrites the root's
   dependency too; the aliases `cron-4.4.1` and `cron-4.4.2` keep their versions. luxon's row
   reads the copy cron loads (`LOADED_BY`), and a list's row reads `tested` when the installed
   release is one of its floors. Then `npm
   install --no-package-lock`.
2. It prints a table, also in the job summary: per range the tested floor, the
   lockfile's version, the version installed where Node loads it, and `tested`, `newer
   than tested` or `OUT OF RANGE`; Express's own dependencies are listed for reference.
3. `nest-ultrafast check` on every difftest app (any refusal or `NU0010` fails it), then
   per mode `difftest/run.mjs`, `wiring.mjs`, `shutdown.mjs`, `observe.mjs`, since
   M16 `startup.mjs` and `logs.mjs`, since M17 `schedule.mjs`, since M23 `wire.mjs` and since M24 `ws.mjs` and `io.mjs`, then
   `cargo test --locked -p nest-ultrafast-runtime --test serve_static --test config --test
   jwt --test file_type --test file_type_inflate --test cron` (since M11 also the
   jsonwebtoken and ms ports, since M16b the file-type port and its inflater against the
   newest strtok3, token-types and @tokenizer/inflate in range, since M17 the cron and luxon
   port against the installed cron and the newest luxon 3.x).
   A failed step does not stop the others, so the summary is complete; any failure
   exits 1, and on red the summary says what to do (reproduce with `--pin`, then raise
   the floor after re-measuring, fix the reproduction, or lower the ceiling).

**The `floor` job** (since M16) runs the same script pinned to the oldest releases the
ranges accept, in both modes: since M18 `--pin @nestjs/core@12.0.1 --pin
@nestjs/common@12.0.0 --pin @nestjs/platform-express@12.0.1 --pin express@5.2.1` (core and
the adapter at 12.0.0 need `--legacy-peer-deps`; 12.0.1 runs the same JavaScript; express
is pinned because each single range becomes an override, which would otherwise put 5.3.0 under the
adapter 12.0.1), `--pin @nestjs/swagger@12.1.2`, and since M17 `--pin
@nestjs/schedule@12.0.0 --pin @nestjs/throttler@6.6.0`. Under a release before a fix
(`FIXED_IN` of `frontend/lib/versions.mjs`) the check refuses the forms that would answer
differently, with a message naming `<package> <installed>, before <fix>,`; an app refused
only by such messages is left out and named in the summary (and a script whose fixed app
it is, such as `shutdown.mjs` for `bootstrap`, is skipped and named), so the job stays
green while any other refusal or mismatch fails it. At the M18 floors that leaves out
`bootstrap` (its `'Mixed/Case/'` exclude entry, before core 12.6.1), `multer`,
`sample-29-file-upload` and `einvoice-nest` (file uploads, before 12.5.0), and
`schedule-jobs` and `schedule-shutdown` (`waitForCompletion`, before schedule 12.0.3). Rule
6 of the script (since M18) leaves out by name, below a release, an app that cannot be
compared there for another reason (`LEFT_OUT`): `params-uuid` below common 12.1.2, whose
`ParseUUIDPipe` options the older types lack (`nest build` fails too), and `caught-errors`
below common 12.2.0, whose `GET /log/lines` the binary refuses at run time. M18 also made
the script take the range two registries both accept for one package (Nest core's
`@nestjs/platform-express >=12.0.0` and multer's `>=12.5.0`), list instead of fail the rows
of a registry the check refuses at the floor (multer's, file-type 22.0.2 under common
12.0.0, whose port tests are then left out), and check every difftest app, with or without
a `package.json` of its own. What the reproduced switches answer at the floor is proven
there: the cases M18 added (`exceptions`' `/codes/*`, `params`' `/uuid/*`, `pipeline`'s
falsy `constructor` keys, `providers`' `/hooks/order`) answer differently at 12.0.1 than at
12.6.3 in real Nest (22 of them), and the prefix apps' 404s (R1, R2), `req-res` and
`middleware` (R10), `startup.mjs` and `logs.mjs` (R5 to R8, R12, R13) did before the
switches landed. Measured locally at `5a21bc4` in both modes (Apple M5, Node.js 26.15.0):
the only failing rows were `caught-errors`' `GET /log/lines`, now left out by name
(`3f9733b`). M16's floor run at 12.5.0 is in
[history/measurements.md](history/measurements.md#nest-core-floor-1250-m16); multer's
release differences are checked by `tests/multer.rs` at 12.5.0 to 12.7.2. Details:
[Releases before a fix](diagnostics.md#releases-before-a-fix).

Locally, `node scripts/ci/drift.mjs [--mode engine|native|both] [--pin name@version]`
works in a scratch copy of the checkout (`--in-place` is refused unless `CI=true`). On
macOS arm64 (Apple M5, Node.js 24.21.0, 2026-12-14), `node scripts/ci/drift.mjs` exited
0 after about 4.5 minutes. It installed `@nestjs/*` 12.6.3 (floor 12.6.2), `dotenv`
18.0.10 (floor 18.0.3) and `es-toolkit` 1.54.0 (floor 1.53.1); everything else was
newest at its floor. `check` refused nothing and reported no `NU0010`; the difftest
matched 656/656 in engine mode and 656/656 in native mode, wiring 14/14, shutdown 3/3
and observe 6/6 in both, and the runtime's port tests passed. Negative controls, each
exit 1: `--mode engine --pin keyv@6.2.0` (above its ceiling) showed `OUT OF RANGE`, one
app refused and 11 `NU0010`; a scratch copy whose dotenv port no longer turned `\r`
escapes into the character failed the config app (75/76) and `dotenv_parse_is_dotenvs`;
`--pin keyv@99.0.0` (npm cannot install it) stopped with a red summary.

The full corpus is run by hand and its results are committed; CI runs the apps
committed as matching, as a guard. The [benchmark](benchmarks.md) is not part of CI (it
needs oha and about 15 minutes for the database suite). Locally, the difftest and the wiring check also matched on
Node.js 22.22 at M3a (8/8, 28/28, 104/104, 45/45, 46/46), and `cargo check` passes on
Rust 1.89 (at `57473f4`, with and without the runtime's `prisma` feature).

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
| `stdout`  | no       | `true`: also compare what each server printed to stdout while the case ran ([above](#normalization)) |
| `mask`    | no       | `{ "body": [[regex, replacement], ...], "headers": { name: [...] } }`, replaced in both responses before comparing; only for values that differ on every run ([above](#masks-for-random-values)) |
| `jwt`     | no       | `{ "secret": "..." }`: the answer holds JSON Web Tokens signed with this secret, compared by the [JWT rule](#json-web-tokens) instead of byte for byte |
| `write`   | no       | `{ "views/a.hbs": "text", "views/b.hbs": null }` (M22): files of the app written (`null`: removed) before the request, for both servers at once; put back after the last case. Not with a fixed port |
| `sse`     | no       | `{ "ms": n, "closeAfterMs": m, "bucketMs": b }` (M20): read an event stream over a raw socket for n ms (closing it after m ms, as a client that goes away) and compare a transcript: the head line by line in order (names lower-cased, `Date`'s value left out), then each chunk of the chunked body with the b-ms bucket (default 100) of its arrival, and `end`. Chunk sizes are compared as numbers (hyper writes upper-case hexadecimal, Node lower case). Chunk boundaries are compared only when the difftest's Node coalesces chunked writes (`SSE_CHUNKS` in `lib.mjs`: nodejs/node#64987, 26.9.0 and 24.22.0 on): older releases send each write as a chunk of its own, the binary cuts them as the newer ones do, so under an older Node the chunks that arrive in one bucket are joined on both sides first and the bytes, their order and their buckets are compared ([Known differences](diagnostics.md#known-differences)); the run prints which of the two it did |

A case does not state the expected response. The oracle produces it on every run.

Node's client sends a body on `GET` without a `Content-Length`, which Node's server then
rejects before Nest sees it. Give such a case an explicit `Content-Length` header.

## Adding an app

1. Create `difftest/apps/<app>/` as an ordinary Nest app, with `package.json`,
   `tsconfig.json`, `tsconfig.build.json`, `nest-cli.json` and `src/main.ts`. Pin the
   `@nestjs/*` and `typescript` versions as `hello-world` does. Do not add anything for
   nest-ultrafast: the point is that the app is unchanged.
2. The app must read its port from `PORT` (`app.listen(process.env.PORT ?? <n>)`, `||`,
   or `ConfigService`'s `get('PORT')`), because the runner assigns ports through it.
3. Run `npm install` at the root. The app becomes an npm workspace through the
   `difftest/apps/*` glob.
4. Add `difftest/cases/<app>.json`. The runner picks up every cases file. A cases file
   without a matching app directory makes the run fail.
5. If the app needs variables in the process's environment, add
   `difftest/cases/<app>.env.json` ([variables of the process](#variables-of-the-process));
   env files go in the app's directory.
