---
title: How it works
description: The nest-ultrafast pipeline from TypeScript to a native binary - the frontend, the JSON IR, the translator, the runtime, dependency injection and the package layer.
---

# How it works

`nest-ultrafast build --app <dir>` runs three stages, and `crates/nest-ultrafast-cli` is only glue between them:

1. **frontend** (`frontend/`, Node.js) reads the application with the TypeScript compiler API and prints either the IR or a list of diagnostics as JSON.
2. **translate** (`crates/nest-ultrafast-translate`) parses the IR, applies Nest's semantics and prints one Rust source file.
3. **cargo** builds the generated crate in `<app>/.nest-ultrafast/` against `crates/nest-ultrafast-runtime` and copies the binary to `<app>/dist/app`.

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
        ▼
 <app>/dist/app       native executable
```

Each layer owns one kind of knowledge, so when a behavior is wrong there is one place to fix it.

## Frontend: facts about the program

- Loads the project the way `nest build` does and runs a **full type check**. A program that `tsc` rejects is reported as `NU0000` and is not translated.
- Identifies decorators and `NestFactory` by **symbol resolution**, by where the symbol is declared (`@nestjs/common`, `@nestjs/core`), not by its local name. `import { Get as Read }` works, and a local function named `Get` is not mistaken for Nest's.
- Records each dependency's **token** the way TypeScript writes it into `design:paramtypes`, or what `@Inject(token)` names.
- Records **what a class reference evaluates to while decorators run**: it walks the files from the entry file the way Node loads them, and marks a reference to a class whose file is still loading as `undefined` (CommonJS) or a `ReferenceError` (an ES module). That is how circular imports break Nest apps, and what Nest's errors for them report.
- Reads each method body into IR statements: a faithful transcription of a JavaScript subset, not an evaluation.
- Does **not** interpret those facts. It does not join `@Controller('/items/')` with `@Put('/one/')`, and it does not decide which `@Header` wins. The raw facts go into the IR.

## The IR boundary

The frontend and the translator meet at a versioned JSON document (`irVersion`, currently 10), defined on the Rust side in `crates/nest-ultrafast-translate/src/ir.rs` with `deny_unknown_fields`. A breaking change bumps the version in both halves, and the translator refuses a mismatched one.

- **Each half can be replaced.** The TypeScript reader can move to another TypeScript implementation without touching the Rust side.
- **Each half can be tested alone.** `tests/codegen.rs` feeds a hand-written IR document to the code generator; no Node is involved.
- **`--emit` shows the boundary.** It prints the IR and the generated Rust.

The frontend pins **TypeScript 6.0.3**: it needs the programmatic compiler API (`ts.createProgram`, the type checker, `ts.getDecorators`), which TypeScript 7, the native port, drops.

## Translate: Nest semantics

`nest.rs` holds the Nest rules that need no JavaScript evaluation: path joining, default status codes, `@Header` order, the built-in exceptions, which request part each parameter decorator reads, the global prefix and its exclusions, and the registration order. `wiring.rs` resolves the module graph with the runtime's own container. `codegen.rs` prints one Rust struct per provider and controller and one Rust method per TypeScript method; `handler.rs` lowers each body to **one runtime call per JavaScript operation**.

```ts [difftest/apps/params/src/users.controller.ts]
@Delete(':id')
@HttpCode(204)
remove(@Param('id', new ParseIntPipe()) id: number) {
  if (id === 0) {
    throw new NotFoundException(`User ${id} not found`);
  }
  return { removed: id };
}
```

```rust [nest-ultrafast build --emit (excerpt)]
/// `@Delete(":id")` remove (src/users.controller.ts:28)
fn remove(self: &Arc<Self>, mut v_id: Value) -> Outcome {
    let this = self;
    if (Value::Bool(js::strict_equals(&v_id.clone(), &Value::Number(0.0)))).truthy() {
        return Err(Thrown::builtin(404, "Not Found", &[js::template(&["User ", " not found"], &[v_id.clone()])?]));
    }
    return Ok(Value::object(vec![("removed", v_id.clone())]));
    Ok(Value::Undefined)
}
```

`===` on numbers, `${id}` through `String()`, the key order of `{ removed: id }`: each is a call into the runtime's `js` module, which follows JavaScript's rules. Comments in the generated code point back to the TypeScript source lines.

## Runtime: Express, Nest and JavaScript

`crates/nest-ultrafast-runtime` is everything observable on the wire, written to match a NestJS 12 app on `@nestjs/platform-express` (Express 5) on Node:

| Module | Reproduces |
| --- | --- |
| `server.rs` | a hyper HTTP/1.1 server on tokio, dual-stack like Node, header values read as Latin-1 |
| `router.rs`, `path_pattern.rs` | Express 5 matching; path-to-regexp 8 syntax for `setGlobalPrefix()` exclusions |
| `querystring.rs`, `body.rs`, `request.rs` | `req.query`, Nest's default JSON and urlencoded parsers, what `@Param`/`@Query`/`@Body`/`@Headers` read |
| `pipes.rs`, `pipeline.rs`, `validation.rs` | parse pipes, the router execution context (guards, interceptors, pipes), `ValidationPipe` |
| `exception.rs`, `dispatch.rs`, `express.rs` | `BaseExceptionFilter`, route dispatch and 404s, `res.send` (content types, `ETag`, freshness, `HEAD`) |
| `di.rs`, `realm.rs` | Nest's DI container; the realm lock |
| `js/` | JavaScript values, promises and the microtask queue, `console.log` (`util.inspect`), `JSON`, timers, `randomUUID()` |
| `serializer.rs` | `ClassSerializerInterceptor` (class-transformer's `instanceToPlain`) |
| `middleware.rs`, `packages/` | Express's layer stack after the routes; the supported packages |
| `signal.rs` | `app.enableShutdownHooks()` |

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

Node runs each event-loop callback and then drains the microtask queue before it runs the next callback. Nothing a translated handler awaits waits for I/O, so the **realm lock** is held for one such callback: the dispatcher takes it, calls the handler, runs the microtask queue until it is empty and serializes the reply. Requests on different connections never interleave, as in Node. HTTP parsing, body parsing, routing and writing the response still run in parallel on the tokio runtime.

The one real wait so far is a timer: `await new Promise(resolve => setTimeout(resolve, ms))`. A handler waiting for a timer does not hold the lock, so other requests run meanwhile, as on Node's event loop.

## Packages

Most corpus apps that do not build are blocked by a package rather than by Nest's core. M5 adds the layer those packages go into: each supported package, identified by its import specifier, has **one module in each half** (frontend, translator, runtime) behind a registry, and the core never names a package. See [Packages](./packages).

::: info Rejected designs
**Special cases in the core** (`if (name === 'ServeStaticModule')`) would spread every package over every core file. **Translating the package's JavaScript** reaches `fs`, streams and Express internals, far outside the translated subset. **Embedding a JavaScript engine** would lose the point of the project: no JavaScript at run time.
:::

The full design notes, with every rule and its source, are in [docs/architecture.md](https://github.com/junjuny0227/nest-ultrafast/blob/main/docs/architecture.md).
