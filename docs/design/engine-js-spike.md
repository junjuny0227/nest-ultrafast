# engine-js spike: should an embedded engine run allowlisted npm packages?

Status: a measured go/no-go spike, not a feature (owner's order of 2026-12-22, after
M17b). Nothing of it ships. The prototype is the local branch `spike/engine-js` (tip
`c6b69b6`, three commits on `468edb7`), which was not pushed; its scripts and raw results
are listed under [Method](#method). Measured on 2026-12-23/24 (KST) on an Apple M5 (10
cores, 32 GiB, macOS 27.2.1, arm64) against NestJS 12.6.3 on Node 26.15.0, rustc 1.98.1,
oha 1.17.0, with main at `468edb7` (0.15.0). Other jobs shared the machine: the 1-minute load average was 8 to 11 during the load test.

## The question

Should nest-ultrafast build an opt-in `engine-js` mode: an embedded JavaScript engine that
runs **allowlisted pure npm packages** (zod, uuid, js-yaml, lodash, ...) called from the
application, while Rust keeps HTTP, DI and the application's own translated code? It
would be a stepping stone; the long-term goal stays everything in Rust.

The [first interop spike](js-interop-spike.md) measured engines in isolation and
recommended against an interop milestone. Its smallest paying option was "A with QuickJS,
pure packages only". It did not wire an engine into nest-ultrafast's own runtime, did not
measure the conversion of the runtime's values, and did not check reach against the
current numbers. This spike closes exactly those gaps and ends in go or no-go against five
criteria set for it (G1 to G5).

## Short answer

- **No-go.** The prototype works and is cheap, but it does not move the yardstick. G1
  (byte-exact), G2 (isolation) and G3 (cost) hold; G5 (build) holds with one workflow line;
  **G4 (reach) fails by an order of magnitude**.
- **Reach, measured first.** Of today's 11,478 diagnostics of the real-app corpus, the
  allowlist as defined (leaf calls of pure packages on plain data) removes **56 (0.49%)**,
  in 9 apps, none of which gets near zero; **0 apps** reach zero blockers and **0 of the
  27 failing samples** would pass `check`. G4 asks for 5% (574), one app or one sample.
  Even every diagnostic of any pure package, of any kind, is only 153 (1.33%).
- **The real prototype confirms it.** With zod and uuid allowlisted, the seven corpus apps
  that call them lose 54 diagnostics, but 41 others surface behind them (NU0004 reports the
  first problem of a method): **net 13**. orderrestro's 14 zod calls only turn into
  "the schema is a value of a workspace package", because its schemas live in its own
  workspace library.
- **It works where it applies.** QuickJS (rquickjs 0.15.0) behind a cargo feature
  `engine-js`, a foreign call site in the IR, LIR `Op::CallForeign` in the VM, copies and
  opaque handles at the boundary: a difftest app with zod and uuid routes matches
  `node dist/main.js` byte for byte, **15/15** (a negative control drops it to 8/15).
- **Cost.** +1.22 MB engine (+0.47 MB bundle per app for zod and uuid), +36 ms start (30 ms
  of it creating the engine and evaluating the bundle), +11 MiB idle; package routes serve
  **0.43 to 0.61 of Node's requests per core** (0.54 to 0.78 of Node's total). Per call, QuickJS is 11 to 124 times slower than Node, and copying
  a small object across costs about 1.2 µs.
- **What to do instead:** the samples that move the yardstick (18-context, 28-sse, +1 each)
  and M17c (fire-and-forget promises: 218 visible sites, more than every pure-package
  diagnostic together). Revisit engine-js when the corpus's remaining blockers are mostly
  package calls, see [Revisit when](#revisit-when).

## Method

All of it is reproducible from the scripts below. They are kept on the local branch
`spike/engine-js` (under `spikes/engine-js/`) and with the spike's report in the owner's
briefs directory; they read `corpus/real/results.json` and the corpus cache and change
nothing in the repository.

- **Reach** (`reach.mjs`, `tier.py`). Inputs: `corpus/real/results.json` as committed at
  `468edb7` (measured at `af8ffbf`, Node 26.15.0): 11,478 diagnostics in 39 measured apps
  (3 of the 42 are `install_error`); and `check --json` of the 39 official samples with
  main's CLI (12 pass, as on the roadmap). A diagnostic is a **package call** when its
  message says "`X()` is code of the package P: calling it is not supported", or it is an
  NU0004 "this call is not supported yet" whose callee is imported from P (2,246 call
  diagnostics, 1,216 of them on a package, plus 8 reads of a package's value). Each
  package is classified as `spikes/js-interop/scripts/scan.mjs` does (esbuild browser build, node build when the
  browser build does not bundle): pure, shims, crypto, host, native, does not bundle; and
  further: a workspace package of the app's own repository is application code (209
  sites), a browser build that still needs `fetch`, `crypto.subtle`, `structuredClone`,
  XHR or WebAssembly is not pure (36 sites), and by hand typeorm, drizzle-orm,
  sequelize-typescript, the AWS SDK, pino, the OpenTelemetry API, rxjs, class-validator,
  class-transformer and handlebars are excluded although their browser build bundles clean
  (I/O, application classes or callbacks). Each remaining site's shape is read from the
  TypeScript AST at its location and reviewed by hand:
  - **A**, the allowlist as the spike's brief defines it: a leaf call of the package's own import
    binding or namespace, plain data in and out, no function, `this` or `new` argument,
    class pure or shims;
  - **B**: A plus packages that need a host `crypto` shim (hash, HMAC, random bytes:
    bcryptjs, jsonwebtoken, speakeasy, generate-password, @internxt/lib);
  - **C**: B plus calls that need package objects kept in the engine as **opaque
    handles** (zod schemas defined in application or workspace code, dayjs and luxon
    chains, crypto-js word arrays, protobuf descriptors, csv streams).
  Excluded outright: chalk (its colour level comes from the TTY and environment), qrcode's
  `toDataURL` (a canvas in the browser build), two calls with a function argument. An app
  or sample counts only if nothing else blocks it.
- **Prototype** (branch `spike/engine-js`):
  - frontend (`frontend/lib/foreign.mjs`, two hooks in `handler.mjs`, one IR field): with
    `NEST_ULTRAFAST_ENGINE_JS=1` (a spike switch), a call or property read declared in the
    `.d.ts` of an allowlisted package (zod, uuid) becomes a **foreign site**: the largest
    expression around it made only of package code, literals and object/array literals,
    with every application value passed in as `$i` and compiled as usual
    (`z.object({ name: z.string().min(1) })` is one site; `schema.safeParse(body)` is
    `$0.safeParse($1)`). esbuild 0.28.2 bundles all sites (browser platform, minified,
    names kept) into one script in the IR. A function argument, spread or optional chain
    on a package value is a located NU0010;
  - IR `Expr::Foreign { site, args }` and `Program.foreign`; LIR `Op::CallForeign { site,
    argc }` and `Program.foreign` (left out of the JSON when absent);
  - engine: the VM arm calls `nest_ultrafast_runtime::foreign::call`; startup evaluates
    the bundle, or refuses to start ("built without the `engine-js` feature");
  - runtime (`foreign.rs`, behind the cargo feature `engine-js`, default off; rquickjs
    0.15.0 = QuickJS-ng, feature `parallel`): **one engine instance** behind a mutex
    inside the realm lock; plain data (primitives, arrays, objects whose prototype is
    `Object.prototype` or `null`) crosses as a **copy** both ways, key order kept; any
    other engine object stays in the engine as an **opaque handle** (the runtime's
    `NodeObject::Opaque`), freed when the runtime drops its last reference; a thrown value
    becomes a non-exact `Thrown::Error` (Nest answers 500 and logs), because QuickJS's own
    error texts differ from V8's; a returned promise, a runtime `Date` or class instance,
    and a string with a lone surrogate are refused at run time; `crypto.getRandomValues`
    reads `/dev/urandom`;
  - the native backend refuses `Op::CallForeign` (engine mode only; no native printer).
- **Difftest app** `engine-js` (Nest 12.6.3): `POST /zod/parse` (`CatSchema.parse(body)`:
  the data, or a ZodError = 500), `POST /zod/safe` (`safeParse`, 400 with
  `result.error.issues`), `GET /uuid/v4` (v4 shape: `validate`, `version`, length, parts),
  `GET /uuid/validate/:id`, and `GET /plain` without a package; 15 cases (valid, unknown
  keys stripped, wrong types, missing fields, too many tags, a float age, an array body,
  non-ASCII, uuid v4/v7/nil/invalid), run by `difftest/run.mjs` against
  `node dist/main.js`.
- **Measures** (`measure.mjs`, `foreign_bench.rs`, `node-bench.mjs`, as
  [bench/](../../bench/README.md) does): engine size as a clean `cargo build --release
  --locked -p nest-ultrafast-engine` in one worktree and target directory (main's commit,
  then the spike with the feature off, then on); start = spawn to the first 200, 10
  launches after one discarded; idle RSS 500 ms after ready; load with oha, 50
  connections, keep-alive, 2 s warm-up, 5 s measured, 3 repeats on a fresh server each,
  sides alternated, with the server's CPU time from `ps` (cores = CPU seconds / wall
  seconds); per call, median of 7 batches of 20,000 after a warm-up.
- **Build** (`linux.sh`, `ubuntu-musl.sh`): `cargo +1.89` (the workspace MSRV); the
  darwin-x64 cross build; the runtime's boundary test with the feature, built and run in
  Linux containers for the four Linux targets, and once more the way `release.yml` builds
  musl (Ubuntu 24.04 runner image, plain gcc).

## Results

### Reach

| tier | diagnostics removed | of 11,478 | apps touched | apps at 0 | samples newly passing `check` |
| --- | ---: | ---: | ---: | ---: | ---: |
| A, the allowlist (pure leaf calls on plain data) | 56 | 0.49% | 9 | 0 | 0 |
| A+B, with a host crypto shim | 78 | 0.68% | 10 | 0 | 0 |
| A+B+C, with opaque handles | 114 | 0.99% | 13 | 0 | 0 |
| ceiling: every diagnostic of any kind attributed to a pure, shims or crypto package | 153 | 1.33% | | 0 | |

- Packages (A+B+C): uuid 38, zod 16, js-yaml 11, jsonwebtoken 9, bcryptjs 7, crypto-js 6,
  dayjs 5, @otplib/core 3, speakeasy 3, then one or two each for ms, lodash, ini, bip39,
  prettysize, xml-js, csv-parse, csv-stringify, luxon, nanoid, @bufbuild/protobuf and
  generate-password. Tier A alone is uuid 38, js-yaml 11, ms 2 and one each of lodash,
  ini, xml-js, prettysize and bip39.
- The touched apps stay far from zero: drive-server-wip 1,224 to 1,185 with all tiers,
  siftgate 2,127 to 2,106, orderrestro 1,700 to 1,686, shipkeep 1,003 to 988,
  nestjs-boilerplate 68 to 63, veganify-api 61 to 59, e-invoice-eu 12 to 11 (the rest of it
  is `@e-invoice-eu/core`, a workspace library that needs files and processes).
- Why no app reaches zero: 11 apps have TypeScript errors of their own (NU0000), which
  hide every other diagnostic, and the other small ones (2 to 14 diagnostics) are blocked
  by the Fastify adapter, `main.ts` forms, host packages or a workspace library. None of
  the 12 smallest apps' diagnostics is a pure-package call.
- Where the corpus's package calls and reads are (1,224): does not bundle 423 (sequelize
  333), workspace code 209, Node built-ins 168, host packages 121, pure 92, the
  hand-excluded ORM, AWS SDK, tracing, rxjs, class-validator/transformer and handlebars
  126, Web APIs 36, crypto 28, native 13, not installed 5, shims 3.
- **Samples: none.** No failing sample has a pure-package call among its diagnostics.
  Their package calls are mongoose, sequelize, bull, drizzle-orm and `@nestjs/storage`.
  The two samples named after pure packages fail on Nest core: **35-zod-validation** on
  `StandardSchemaValidationPipe` and `@Body({ schema })` (NU0006, NU0003),
  **36-valibot-serializer** on `StandardSchemaSerializerInterceptor` and
  `@SerializeOptions` (2 NU0001). They need the standard-schema pipe and interceptor in
  the Rust core first, and then either their schema (a `z.object({...})` in a DTO file)
  living in the engine as a handle (tier C), or a Rust port of the small zod and valibot
  subset they use.

**Measured with the prototype itself** (`check --json` of the spike's CLI on the seven corpus
apps that call zod or uuid; with the switch off every count equals `results.json`):

| app | off | on | gone | surfaced |
| --- | ---: | ---: | ---: | ---: |
| orderrestro | 1,700 | 1,698 | 14 | 12 |
| shipkeep | 1,003 | 998 | 13 | 8 |
| siftgate | 2,127 | 2,125 | 7 | 5 |
| drive-server-wip | 1,224 | 1,222 | 14 | 12 |
| scrape-dojo | 247 | 243 | 4 | 0 |
| currencyinfo | 75 | 76 | 1 | 2 |
| kan | 289 | 290 | 1 | 2 |
| **total** | **6,665** | **6,652** | **54** | **41** |

The 41 that surface are the method's next problem (NU0004 reports the first one per
method): unsupported calls, unawaited async calls, `??=`, a computed key, and
orderrestro's zod schemas, which are values of its workspace package
`@nodedr-restaurant/types` (12). Three are the prototype's own refusals: a function passed
to zod (`.refine()`, `.transform()`) in currencyinfo and kan, and an optional chain on a
zod result in kan.

### Correctness

| run | cases equal to `node dist/main.js` |
| --- | ---: |
| `engine-js` difftest app, engine mode, feature on | **15/15** |
| negative control: object literals of a site reversed (zod's key order changes) | 8/15 |
| the same app with the switch off | refused at build: 4 located NU0010 (`CatSchema.parse()`, `.safeParse()`, `uuidv4()`, `validate()`) |
| the engine built without the feature, given the engine-js app | refuses to start: "this program calls the npm packages uuid@14.0.3, zod@4.6.7 (engine-js), and this engine was built without the `engine-js` feature" |

The runtime's boundary test (`tests/foreign.rs`) checks that copies keep key order and do
not alias (a mutation in the engine does not reach the runtime's object), holes and
`undefined`, a class instance staying a handle that another site can use, the handle's
release once its last reference is gone (after the benchmark's 142,000 failed `safeParse`
calls, one handle is live: the schema), a throw as a non-exact error, and the refusals.

Where the exactness ends: an error the package throws is answered as Nest answers any
non-HTTP error (500), and its text is never claimed exact, because an error QuickJS itself
raises (`TypeError` texts) differs from V8's. Reading `e.message` of such an error is a
run-time refusal. zod's issue messages are zod's own code, so they are exact.

### Size

| build | engine binary | over main |
| --- | ---: | ---: |
| main, `468edb7` (darwin-arm64) | 13,710,752 B | |
| spike, feature off | 13,711,232 B | +480 B |
| spike, feature on | 14,935,136 B | **+1,224,384 B (+1.22 MB)** |
| darwin-x64, feature off / on | 14,424,984 / 15,607,864 B | +1,182,880 B |

The feature-off engine is **not byte-identical**: 480 bytes come from the LIR schema (the
new op and field are always deserializable) and the refusal message. Putting
`Op::CallForeign` and `Program::foreign` behind the same cargo feature in the LIR crate
would make it identical, at the price of two LIR shapes. Its behaviour is unchanged: with
the switch off, the spike's CLI prints the same IR and LIR as main's (`build --emit`) for
73 of the 77 difftest apps, 70 byte for byte and 3 Swagger apps once the swagger-ui-dist
file times their IR records are masked (the worktree's install is newer). The other 4 are
the Prisma apps, which read the one generated Prisma client in `node_modules`; it differs
between the two checkouts, and the spike does not touch it.

Each application adds its bundle: zod 4.6.7 and uuid 14.0.3 are 471,327 bytes minified, so
the `engine-js` app's program is 512,443 bytes and its binary 15,361,856 bytes (a
hello-world on the default engine: 13,640,112).

### Start and memory

| server | ready after spawn (median of 10) | idle RSS |
| --- | ---: | ---: |
| `engine-js` app, feature-on engine | 50.2 ms (34.6 to 53.0) | 33.3 MiB |
| hello-world, default engine | 13.9 ms | 21.9 MiB |
| `node dist/main.js`, `engine-js` app | 160.4 ms | 110.9 MiB |
| `node dist/main.js`, hello-world | 139.7 ms | 102.7 MiB |

In process, creating the engine and evaluating the 471 kB bundle takes 29.8 ms. Every
application with a bundle pays it at startup; a lazy start would move it to the first call.

### Speed

Requests per second, median of 3 (lowest to highest), the server's cores, and the
requests per core:

| route | engine-js | cores | per core | Node | cores | per core | of Node per core | of Node total |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `GET /plain` (no package) | 69,239 (65,032 to 70,530) | 1.97 | 34,408 | 57,776 (57,351 to 78,817) | 0.98 | 58,955 | 0.58 | 1.20 |
| `GET /uuid/v4` (4 foreign calls) | 28,205 (27,729 to 30,306) | 1.18 | 24,741 | 52,371 (50,282 to 55,180) | 0.91 | 57,139 | **0.43** | 0.54 |
| `POST /zod/safe`, valid | 28,389 (27,758 to 29,183) | 1.24 | 22,979 | 39,386 (34,075 to 39,595) | 0.86 | 44,994 | **0.51** | 0.72 |
| `POST /zod/safe`, 2 issues (400) | 22,919 (22,483 to 23,396) | 1.17 | 19,930 | 29,331 (28,455 to 30,833) | 0.93 | 32,590 | **0.61** | 0.78 |

p99 latency: engine-js 1.7 to 7.9 ms, Node 2.1 to 7.1 ms. Peak RSS under load: 34 to 35
MiB against 153 to 217 MiB. Package code runs on one core (one engine under the realm
lock), so the package routes use 1.2 cores where the HTTP layer alone uses 2.

Per call (median of 7 batches of 20,000; Node runs the package directly, no boundary):

| call | engine-js | Node |
| --- | ---: | ---: |
| a site with no arguments | 75 ns | |
| echo a 10-character string | 0.30 µs | |
| echo the 3-field cat object | 1.17 µs | (JSON round trip of it: 0.20 µs) |
| echo a 20-field object | 4.55 µs | |
| zod `safeParse`, valid | 6.17 µs | 0.10 µs |
| zod `safeParse`, 2 issues (result holds a ZodError handle) | 9.48 µs | 0.39 µs |
| uuid `v4()` | 10.14 µs | 0.08 µs |
| uuid `validate()` | 0.50 µs | 0.05 µs |

The value conversion is the cheap part on a route (about 1 to 5 µs for request-sized
objects, a fifth of a zod parse). QuickJS's interpreter is the expensive part: 11 to 124
times Node's JIT per call, about what the first spike measured (4 to 19 times on heavier
calls). `uuid.v4()` is slow because the spike's `getRandomValues` opens `/dev/urandom` on
every call; a pooled source would take most of its 10 µs away.

### Build

| check | result |
| --- | --- |
| MSRV: `cargo +1.89 check -p nest-ultrafast-engine --features engine-js`, boundary test on 1.89 | passes |
| darwin-arm64 | builds, all of the above |
| darwin-x64 (cross build on arm64) | engine and test build; not run (no Rosetta on this machine) |
| linux-arm64-gnu (Debian 12 container, gcc 12, rustc 1.100.1) | boundary test passes |
| linux-x64-gnu (the same, emulated amd64) | boundary test passes |
| linux-arm64-musl and linux-x64-musl (Alpine, native musl gcc) | boundary test passes |
| linux-arm64-musl **as `release.yml` builds it** (Ubuntu 24.04, plain gcc) | **fails**: cc-rs "failed to find tool `aarch64-linux-musl-gcc`" |
| the same with `apt-get install musl-tools` and `CC_aarch64_unknown_linux_musl=musl-gcc` | passes |
| linux-x64-musl as `release.yml` builds it (emulated amd64) | fails the same way (`x86_64-linux-musl-gcc`); passes with musl-tools and `CC_x86_64_unknown_linux_musl=musl-gcc` |

QuickJS is C, compiled by rquickjs-sys's `cc` build with pregenerated bindings for all six
targets (no bindgen, no libclang). It is the first C code the engine compiles for its
target: `psm` and `stacker`, which compile C today, are build-time dependencies of a
proc-macro. So the two musl release jobs need a musl C compiler: one `apt-get install
musl-tools` step and a `CC_<target>=musl-gcc` variable (required on arm64, where cc-rs has
no `musl-gcc` fallback). No new secret and no new runner. Shipping it would also need a decision the spike leaves open:
the default engine must stay unchanged, so an `engine-js` engine is a **second prebuilt
engine per platform** (+15 MB per platform package, or separate packages).

## Criteria

| criterion | result | met |
| --- | --- | :---: |
| G1 correctness: every spike route byte-exact with Node | engine mode 15/15 (negative control 8/15); native refused, not printed | yes (engine) |
| G2 isolation: feature off = unchanged binary and difftest; refusals stay located | behaviour unchanged (same IR+LIR for every comparable difftest app, the 7 apps' `check` counts equal `results.json`), but the binary is +480 B; every non-allowlisted call keeps its NU0010 and the new limits are located NU0010s | yes, with the 480 B explained |
| G3 cost: engine +3 MB at most; package routes at least 0.3 of Node per core | +1.22 MB (+0.47 MB bundle per app); 0.43 to 0.61 per core | yes |
| G4 reach: +1 sample, or 1 app at 0, or 5% of diagnostics | 0 samples, 0 apps, 0.49% (56 of the 574 needed; prototype on real apps: net 13) | **no, 10x short** |
| G5 buildable on all release targets without new infra | all six targets build (five run the boundary test; darwin-x64 cross-built, not run); the two musl jobs fail as `release.yml` stands and pass with `musl-tools` and a `CC_` variable: one workflow step, no secret, no runner | yes, with one workflow step |

On the criteria themselves: G2's "byte-identical" is stricter than the property it guards
(nothing changes for a default build); "same IR, LIR and difftest; binary delta explained"
is the better test, and identity is reachable by gating the LIR types. G3's per-core bar
favours Node, which runs on one core while the HTTP layer here uses two, so total
throughput (0.54 to 0.78 of Node) is worth reading next to it. G4 is the right gate, and it
is the one that decides: the other four show the mode is feasible, G4 shows it pays nothing
yet.

## Recommendation

**No-go: do not build the engine-js mode now.**

1. **It does not reach the yardstick.** No sample and no app moves. The real apps' pure
   package calls are 0.5% of their diagnostics, and clearing them mostly uncovers the
   next blocker in the same method (net 13 of 54 with the prototype). The corpus is
   blocked by TypeScript errors, Fastify, `main.ts` forms, ORMs, workspace code and core
   language gaps long before it is blocked by uuid or js-yaml.
2. **The samples named after packages need core work first.** 35-zod-validation and
   36-valibot-serializer fail on Nest's standard-schema pipe and interceptor. Once those
   exist in the core, the zod/valibot subset they use can be compared as a Rust port or as
   engine-js handles; today either would be blocked anyway.
3. **The cost is acceptable but not free.** +1.2 MB per engine and a second engine per
   platform, +36 ms start, package code at 11 to 124 times Node's per-call time on
   one core, and a new reimplementation surface (the boundary, `getRandomValues`, the
   error rules), all for under 1% of the diagnostics.

What to do next instead, from the roadmap's candidates:

- **18-context** (a standalone application context) and **28-sse** (server-sent events on
  M17b's timers): +1 sample each, the only candidates that move the yardstick directly.
- **M17c, fire-and-forget promises**: 143 unawaited and 75 `void p` visible sites (218,
  more than every pure-package diagnostic together, 153), and the prototype's corpus run
  surfaced more of them (siftgate).

### Revisit when

- the corpus's remaining blockers in some app are mostly pure-package calls: rerun
  `reach.mjs` and `tier.py` after each milestone (5 minutes) and revisit when tier A (or
  A+B) takes an app to zero or clears 5%;
- the standard-schema pipe and interceptor exist in the core: then measure engine-js
  handles against a Rust port of the zod and valibot subsets for samples 35 and 36;
- or the owner wants libraries the core will never port (ajv-like code generation,
  xlsx-sized parsers): those need handles, promises and probably a second engine
  flavour, which is the first spike's option B, not this one.

If it is revisited, the prototype's design carries over, with this scope (an estimate, not
measured): the allowlist as a frontend registry with each package's version range and
shape checks; handles with release; promises bridged to the microtask queue; a pooled
random source and the crypto shim for tier B; a native printer (or engine-only by
design); an `engine-js` engine per platform in release.yml and npm; difftest apps per
package; about 6 to 9 working days. Still refused: Node I/O, native addons, callbacks into
application code, application classes crossing, package decorators.

## What the spike did not do

- No native backend: `Op::CallForeign` is refused there; a native printer would link the
  same runtime module into each application crate.
- No promise bridge (zod's `parseAsync`, any async package API) and no timers in the
  engine.
- No real-app build: the corpus cross-check ran `check`, not `build` or requests.
- No x64 run on macOS (no Rosetta here) and no full engine build on Linux: the Linux
  checks build and run the runtime's boundary test with the feature, which compiles and
  links all of QuickJS.
- No V8 or deno_runtime flavour: the owner's earlier note named deno_runtime/V8 for
  engine-js; the brief for this spike chose QuickJS, the smallest engine of the first spike
  (V8 would add about 44 MB and change G3, not G4).
- The load numbers are noisy (load average 8 to 11 on 10 cores from other jobs); the
  conclusion rests on G4, which no load can move.
