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

Pre-alpha. Milestone **M0** is done:

- Controllers registered in **one root module** (`@Module({ controllers: [...] })`;
  `imports`, `providers` and `exports` must be empty).
- Route handlers with `@Get`, `@Post`, `@Put`, `@Patch` and `@Delete`, with literal
  paths only.
- Handlers take **no parameters** and are a single `return <literal>;`. Sync and
  `async` handlers both work. The literal is a string, number, boolean, or an
  array/object of those.
- A bootstrap of `NestFactory.create(AppModule)` plus `app.listen(port)`, where the port
  is a number or `process.env.NAME ?? number` (or `||`).
- No dependency injection, guards, pipes, interceptors, exception filters or
  `@HttpCode`. Using any of them is a build error (see
  [docs/diagnostics.md](docs/diagnostics.md)).

Observed so far:

- The difftest app `difftest/apps/hello-world` matches real NestJS on **28/28** cases:
  status, headers and body byte for byte, after the normalization in
  [docs/difftest.md](docs/difftest.md). The oracle was NestJS 12.6.3 on Express 5.3.0
  and Node 26.
- Its release binary is about 0.97 MB (965,744 bytes on macOS).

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
        │             records facts: modules, controllers, decorators, paths, literal values
        │             └─ unsupported code ──► NUxxxx diagnostics, build fails
        ▼
 JSON IR              versioned (irVersion 1), crates/nest-ultrafast-translate/src/ir.rs
        │
        ▼
 nest-ultrafast-translate  Nest semantics without JS evaluation:
        │             path joining, default status codes, route registration order
        ▼
 <app>/.nest-ultrafast/    generated Rust crate (src/main.rs + Cargo.toml)
        │
        ▼
 cargo build          links nest-ultrafast-runtime (hyper; Express 5 res.send semantics)
        │
        ▼
 <app>/dist/app       native executable
```

See [docs/architecture.md](docs/architecture.md) for why the layers are split this way.

## Before and after

`difftest/apps/hello-world/src/cats.controller.ts`, unchanged Nest code:

```ts
@Controller('cats')
export class CatsController {
  @Get()
  findAll() {
    return ['Tom', 'Garfield'];
  }

  @Get('count')
  count() {
    return 2;
  }

  // Registered after `count`, so Express never reaches it: the first match wins.
  @Get('count')
  countAgain() {
    return 'unreachable';
  }
}
```

An excerpt of `cargo run -q -p nest-ultrafast-cli -- build --emit --app difftest/apps/hello-world`:

```rust
/// `CatsController` (src/cats.controller.ts:3)
struct CatsController;

impl CatsController {
    /// `@Get()` findAll (src/cats.controller.ts:6)
    fn find_all(&self) -> Reply {
        Reply::json("[\"Tom\",\"Garfield\"]")
    }

    /// `@Get("count")` count (src/cats.controller.ts:11)
    fn count(&self) -> Reply {
        Reply::text("2")
    }

    /// `@Get("count")` countAgain (src/cats.controller.ts:17)
    fn count_again(&self) -> Reply {
        Reply::text("unreachable")
    }
}

/// `bootstrap()` (src/main.ts:4): `NestFactory.create(AppModule)`, then `app.listen(...)`.
fn main() -> ExitCode {
    // ...
    App::new(Port::env_or("PORT", 3000))
        // ...
        .route(Route::new(Method::Get, "/cats", 200, { let c = Arc::clone(&cats_controller); move || c.find_all() }))
        .route(Route::new(Method::Get, "/cats/count", 200, { let c = Arc::clone(&cats_controller); move || c.count() }))
        .route(Route::new(Method::Get, "/cats/count", 200, { let c = Arc::clone(&cats_controller); move || c.count_again() }))
        .route(Route::new(Method::Post, "/items", 201, { let c = Arc::clone(&items_controller); move || c.create() }))
        // ...
        .run()
}
```

The number `2` becomes the text `"2"` because Nest's Express adapter replies
`res.send(String(value))` for primitives and `res.json(value)` for objects and arrays.

## Verification

```sh
cargo test --workspace                                      # unit + end-to-end tests (needs npm install)
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
npm run difftest                                            # = node difftest/run.mjs
node difftest/run.mjs hello-world                           # one app
```

`npm run difftest` builds each difftest app twice, once with `tsc` (the Node oracle) and
once with `nest-ultrafast build`, sends both the same requests and compares the responses.
See [docs/difftest.md](docs/difftest.md).

## Roadmap

1. **M1**: handler parameters `@Param`, `@Query`, `@Body`.
2. **M2**: dependency injection (providers, constructor injection, module imports).
3. Pipes and exception filters.
4. Parity with nestjs/nest's `sample/01-cats-app`.
5. Growing the [corpus](corpus/README.md) of nestjs/nest sample apps that build and pass,
   and the [compat ledger](compat/README.md) of nestjs/nest's own tests.

## Layout

```
crates/nest-ultrafast-cli/        `nest-ultrafast` binary: runs the frontend, translator and cargo
crates/nest-ultrafast-translate/  IR types, Nest semantics, Rust code generation
crates/nest-ultrafast-runtime/    what generated apps link: routing, Express res.send, 404s, hyper server
frontend/                    TypeScript frontend (Node, typescript 6.0.3) → JSON IR or diagnostics
difftest/run.mjs             differential test runner
difftest/cases/<app>.json    requests per app
difftest/apps/<app>/         unchanged NestJS apps
corpus/                      nestjs/nest sample apps to try (none run yet)
compat/                      plan for porting nestjs/nest's own tests
docs/                        architecture, diagnostics, difftest
```

## License

Apache-2.0. See [LICENSE](LICENSE).
