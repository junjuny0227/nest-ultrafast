# Architecture

`nest-ultrafast build --app <dir>` runs three stages:

1. **frontend** (`frontend/`, Node.js). Reads the app with the TypeScript compiler API
   and prints either the IR or a list of diagnostics as JSON.
2. **translate** (`crates/nest-ultrafast-translate`). Parses the IR, applies Nest semantics
   and prints one Rust source file.
3. **cargo**. Builds the generated crate in `<app>/.nest-ultrafast/` against
   `crates/nest-ultrafast-runtime` and copies the binary to `<app>/dist/app`.

`crates/nest-ultrafast-cli` is only glue. It spawns `node frontend/index.mjs --app <dir>`,
renders diagnostics, calls the translator, writes the generated project (it skips files
whose contents are unchanged, so cargo stays incremental) and runs `cargo build`
(`--release` unless `--debug` is given).

## Layer responsibilities

Each layer owns one kind of knowledge. When a behavior is wrong, there is one place to fix it.

### frontend: facts about the TypeScript program

- Loads the project the way `nest build` does: `tsconfig.build.json` (else
  `tsconfig.json`), plus `sourceRoot`/`entryFile` from `nest-cli.json` (defaults `src`
  and `main`).
- Runs a full type check. A program that `tsc` rejects is reported as `NU0000` and is
  not translated.
- Identifies decorators and `NestFactory` by **symbol resolution**: where the symbol is
  declared (`@nestjs/common`, `@nestjs/core`), not its local name. So
  `import { Get as Read }` works, and a local function named `Get` is not mistaken for
  Nest's.
- Records what it finds: the root module, its controllers in array order, each
  controller's routes in declaration order, raw path arguments, the HTTP method,
  `@HttpCode` and `@Header` arguments, each parameter's decorator, property name and
  pipes, and source locations.
- Reads each handler body into IR statements and expressions (`frontend/lib/handler.mjs`).
  This is a faithful transcription of a small JavaScript subset (`const`, `if`/`else`,
  `return`, `throw new <HttpException>`, literals, templates, property reads, `+`,
  `===`, `!==`, `&&`, `||`, `??`, `!`, `?:`, `String()`, `Number()`, `JSON.stringify()`),
  not an evaluation. Identifiers are resolved by symbol, so a handler parameter, a
  `const` and the global `String` cannot be confused with each other.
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
- **Registration order**: module by module, controller by controller (in `controllers`
  array order), method by method (in declaration order). Express uses the first matching
  route, so this order is observable. In the hello-world app, the second
  `@Get('count')` is unreachable.

`codegen.rs` then prints a `main.rs` with one Rust struct per controller, one method per
handler, and an `App` built from `Route`s in registration order. `handler.rs` lowers each
handler body to Rust over the runtime's JavaScript value type, one runtime call per
JavaScript operation (`a + b` is `js::add(&a, &b)?`; a `TypeError` propagates with `?`
like a JavaScript throw). Comments in the generated code point back to the TypeScript
source lines.

### runtime: Express, Nest and JavaScript semantics

`crates/nest-ultrafast-runtime` is everything observable on the wire, written to match a
NestJS 12 app on `@nestjs/platform-express` (Express 5) on Node:

- `js/`: JavaScript values. Strings are UTF-16 code units, numbers print with
  `Number.prototype.toString`, objects keep JavaScript's property order (integer-like
  keys first) and know whether they have a prototype (`String(req.query)` throws).
  `JSON.stringify` drops `undefined` and escapes like V8; `JSON.parse` reports V8's exact
  error messages, which Nest sends back for a malformed body.
- `router.rs`: Express 5 matching for literal segments and whole-segment `:name`
  parameters. It is case-insensitive, allows one optional trailing slash, compares the
  raw path and percent-decodes parameters (`decodeURIComponent`); a parameter that does
  not decode is a 400, even for a route of another method, as in Express.
- `querystring.rs`: `req.query` with Node's `querystring.parse` (Express 5's `"simple"`
  parser): repeated keys become arrays, `+` is a space, malformed escapes fall back to
  Node's lenient decoder.
- `body.rs`: Nest's default `json()` and `urlencoded({ extended: true })` parsers. They run
  for every request before routing: `type-is` content-type matching, charsets, the 100kb
  limit, the strict JSON mode (and its rewritten V8 message), an empty body as `{}`.
- `request.rs`: what `@Param`, `@Query`, `@Body` and `@Headers` read, including Node's
  rules for repeated request headers (`cookie` joined with `; `, `user-agent` first wins,
  `set-cookie` an array).
- `pipes.rs`: `ParseIntPipe`, `ParseFloatPipe`, `ParseBoolPipe` and their 400 bodies.
- `exception.rs`: `HttpException.createBody`, the built-in subclasses' constructor and
  `BaseExceptionFilter`: key order `message, error, statusCode`, an object response
  sent as is, `{"statusCode":500,"message":"Internal server error"}` for anything else.
- `dispatch.rs`: body parsers, then routes in registration order, then the handler. Nest
  sets the status and the `@Header` headers before the pipes run, so they stay on a 400
  from a pipe. An unmatched request gets `Cannot <METHOD> <originalUrl>` as a 404.
- `express.rs`: `res.send` semantics. It sets `X-Powered-By: Express`, the
  `Content-Type` (`text/html; charset=utf-8` for text, `application/json; charset=utf-8`
  for JSON), `Content-Length` and the weak ETag (SHA-1, base64, like the `etag`
  package). It handles request freshness (`If-None-Match`, `Cache-Control: no-cache`)
  with `304`, strips the entity headers on 204/304, empties the body on 205, serves
  `HEAD` from the `GET` route without a body, and sends `Content-Length: 0` for a
  handler that returns `null` or `undefined`.
- `server.rs`: a hyper HTTP/1.1 server on a multi-threaded tokio runtime. It binds
  dual-stack IPv6 if possible, like Node, and falls back to IPv4. Header values are read
  as Latin-1, as Node does.

A few request shapes are not implemented (urlencoded bracket keys, compressed bodies,
UTF-16/UTF-32 JSON). The runtime answers them with a 500 and a message on stderr instead
of answering something different from Nest; see
[diagnostics.md](diagnostics.md#requests-the-build-cannot-see).

## Why an IR boundary

The frontend and the translator meet at a versioned JSON document (`irVersion`, currently
2). On the Rust side it is defined in `crates/nest-ultrafast-translate/src/ir.rs` with
`deny_unknown_fields`.

- **Each half can be replaced.** The TypeScript reader can move to another TypeScript
  implementation without touching the Rust side, and the code generator can change
  without touching the TypeScript side.
- **Each half can be tested alone.** `crates/nest-ultrafast-translate/tests/codegen.rs`
  feeds a hand-written IR document to the code generator. No Node is involved.
- **`--emit` shows the boundary.** It prints the IR and the generated Rust, so the
  output of each stage can be inspected.
- A breaking IR change bumps `IR_VERSION` in both `frontend/index.mjs` and `ir.rs`.
  The translator refuses a mismatched version.

## Why TypeScript 6

The frontend depends on `typescript` **6.0.3**, pinned exactly in
`frontend/package.json`. It needs the programmatic compiler API: `ts.createProgram`,
the type checker for symbol resolution, and `ts.getDecorators`. TypeScript 7 (the
native port) drops that JavaScript API. 6.x is the last line that has it, so the version
stays pinned until there is a replacement. The IR boundary keeps that switch local to
`frontend/`.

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
