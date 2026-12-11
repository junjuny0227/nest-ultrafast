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
  controller's routes in declaration order, raw path arguments, the HTTP method, the
  constant return value and source locations.
- Does **not** interpret those facts. For example, it does not join
  `@Controller('/items/')` with `@Put('/one/')`. Both raw strings go into the IR.
- Rejects everything outside the supported subset with an `NUxxxx` diagnostic
  ([diagnostics.md](diagnostics.md)).

### translate: Nest semantics

`crates/nest-ultrafast-translate/src/nest.rs` holds the Nest rules that need no JavaScript
evaluation:

- **Path joining**, as Nest's route path factory does it. Every part gets a leading
  slash, empty segments disappear, and the result is never empty
  (`'/items/' + '/one/'` → `/items/one`).
- **Default status**: 201 for `POST`, 200 for everything else.
- **Registration order**: module by module, controller by controller (in `controllers`
  array order), method by method (in declaration order). Express uses the first matching
  route, so this order is observable. In the hello-world app, the second
  `@Get('count')` is unreachable.

`codegen.rs` then prints a `main.rs` with one Rust struct per controller, one method per
handler, and an `App` built from `Route`s in registration order. Comments in the
generated code point back to the TypeScript source lines.

### runtime: Express and HTTP semantics

`crates/nest-ultrafast-runtime` is everything observable on the wire, written to match a
NestJS 12 app on `@nestjs/platform-express` (Express 5):

- `router.rs`: Express 5 literal-path matching. It is case-insensitive, allows one
  optional trailing slash and compares the raw path (`/c%61ts` does not match `/cats`).
- `express.rs`: `res.send` semantics. It sets `X-Powered-By: Express`, the
  `Content-Type` (`text/html; charset=utf-8` for text, `application/json; charset=utf-8`
  for JSON), `Content-Length` and the weak ETag (SHA-1, base64, like the `etag`
  package). It handles request freshness (`If-None-Match`, `Cache-Control: no-cache`)
  with `304`, strips the entity headers on 204/304, and serves `HEAD` from the `GET`
  route without a body.
- `exception.rs`: Nest's `NotFoundException` body, with key order
  `message, error, statusCode`.
- `dispatch.rs`: route lookup, then the handler, then the reply. An unmatched request
  gets `Cannot <METHOD> <originalUrl>` as a 404, as Nest's final handler does.
- `server.rs`: a hyper HTTP/1.1 server on a multi-threaded tokio runtime. It binds
  dual-stack IPv6 if possible, like Node, and falls back to IPv4.

## Why an IR boundary

The frontend and the translator meet at a versioned JSON document (`irVersion`, currently
1). On the Rust side it is defined in `crates/nest-ultrafast-translate/src/ir.rs` with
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

## Why literal values are stringified in Node

A handler's return value becomes the response body through JavaScript itself. Nest's
Express adapter sends `res.json(body)` for objects and `res.send(String(body))` for
everything else. So the exact bytes depend on JavaScript's `String()` and
`JSON.stringify`:

- number formatting (`1e21` → `1e+21`, `3.25`, `-2`),
- object key order (integer-like keys come first: `{"10":…,"name":…}`),
- string escaping.

The frontend therefore rebuilds the literal as a real JavaScript value
(`frontend/lib/constant.mjs`) and stringifies it in the same Node process. The IR
carries the finished string (`{ "kind": "text" | "json", "value": "..." }`), and the
runtime sends those bytes unchanged. Re-implementing these JavaScript rules in Rust would
be a source of mismatches. Running them in Node removes that risk.

A top-level `null` is rejected (`NU0004`, "not supported yet"). For that case Nest
calls `res.send()` with no body, which M0 does not model. A `null` inside an object or
array is an ordinary JSON value.
