# JS-interop spike: can the binary run real npm package code?

Status: a measured spike, not a feature and not a promise (owner decision of 2026-12-14).
Nothing of it ships; the prototype is [spikes/js-interop](../../spikes/js-interop/README.md),
outside the workspace and CI. Measured on 2026-12-15 (KST) on an Apple M5 (10 cores, 32 GiB,
macOS 27.2.1, arm64), Node 26.13.0, rustc 1.98.1, oha 1.17.0. Other jobs shared the machine
the whole time (1-minute load average 3 to 21 during the load test): the load numbers are
noisy, see [Noise](#noise).

## The question

The real-app corpus ([corpus/real/README.md](../../corpus/real/README.md)) found that
packages dominate what keeps real NestJS apps from building: a median of 22 unsupported
packages per app, 410 distinct plain npm packages, and package-by-package support gets no
app to zero known blockers before about fix 80. If application code could call any npm
package, one app would reach zero after 11 fixes and six after 20. (Those are the numbers
of the measurement at 5858dd0 that prompted this spike. The re-measurement at 1012db9, after
the TypeScript 5 and bootstrap work, shows the same picture with more blockers visible: no
app at zero before about the 100th fix package by package; with any npm package callable, 1
app after 2 fixes, 4 after 20. That estimate assumes every package runs, which the results
below show an embedded engine cannot do, so it is an upper bound for interop.) So: can nest-ultrafast
embed a JavaScript engine that runs the real npm package code, at what cost in size,
startup, memory, speed and correctness, and how does that compare with just shipping Node?

## Short answer

- **It works for pure packages, with shims.** QuickJS, Boa and V8, embedded in a Rust
  host, ran zod, uuid, bcryptjs, jsonwebtoken and helmet (as Express middleware on a
  Rust-backed response) with the same results as Node: 34 of 35 differential cases and
  every HTTP answer byte-equal to the Nest app's. jose fails in all three: it needs
  `structuredClone` and WebCrypto. None of the engines provides any of Node's API. Even
  these five packages needed shims for `crypto`, `Buffer`, `process`, `stream`, `util`,
  `events`, `util/types`, timers and `TextEncoder`.
- **Most packages are not pure.** A static scan of the 410 npm packages the corpus apps
  call shows that 120 need sockets, files, processes or threads (`net`, `tls`, `fs`,
  `http`, `child_process`, ...), 5 are native addons and 16 do not bundle. Only **1 of
  the 41 apps** calls nothing but pure or shimmable packages. The median app calls 6
  packages that an engine without Node's I/O cannot run: the database, Redis, S3, mail
  and HTTP clients.
- **Engine cost.** QuickJS adds 1.9 MB but runs package code 4 to 19 times slower than
  Node. On a route that signs a JWT it serves 0.11 of Node's requests per core. V8 serves
  1.1 to 1.4 times Node's requests per core on the two routes, although per call it is up
  to 2.7 times slower than plain Node (a valid zod parse), and it adds 44 MB and still
  brings none of Node's API.
  Boa is 10 to 110 times slower than Node and needs about 100 MiB per instance.
- **The baseline is close.** A Node single executable application (SEA) of the same app
  is one 148 MB file that runs everything, starts in 118 ms and idles at 96 MiB. To get
  near that reach, an engine would have to reimplement Node's I/O.
- **Recommendation: do not make engine interop the next milestone.** The data does not
  support it: it would remove blockers without getting apps to build, and full reach
  means rebuilding Node. Keep nest-ultrafast in the corner only translation reaches
  (2.8 MB, 8 ms start, 7 MiB, 0.84 to 1.55 times Node's throughput), and point users who
  need "any app as one file" to Node SEA as a separate tool. That is not a fallback.
  Details and the cost of the smallest milestone that would still pay are under
  [Recommendation](#recommendation).

## Where npm code would plug in

In engine mode the frontend turns the TypeScript program into IR, `lower.rs` turns that
into LIR, and the prebuilt engine runs LIR on a stack VM over the runtime's own JavaScript
values (`runtime/src/js/value.rs`: `Value::{Undefined, Null, Bool, Number, String, Array,
Object, Promise, Observable}`). JavaScript's semantics (number formatting, key order,
`JSON`, promises and microtasks) are reimplemented in Rust and difftested against Node.
JavaScript runs on one thread at a time (the realm lock, `runtime/src/realm.rs`). A
supported package is one module per layer (frontend, translate, runtime) that reproduces
the package. No package code runs. Package code would have to plug in at four kinds of
places, and they are very different:

1. **A call from application code into a package** (`schema.safeParse(body)`,
   `uuidv5(...)`, `jwt.sign(...)`, `bcrypt.compare(...)`). That would be a new IR/LIR
   operation, roughly `CallForeign(module, export, args)`. The frontend already runs Node,
   so it could bundle the imported packages (esbuild, as the spike does) into one script
   appended to the binary like the LIR payload. Arguments would leave the runtime's
   `Value` as engine values and results would come back the same way. That is a copy:
   identity and later mutation do not cross, unlike JavaScript. A thrown error and a
   returned promise both have to be bridged into the runtime's exceptions and its
   microtask queue. The spike measures exactly this boundary.
2. **Express middleware** (`app.use(helmet())`, cookie-parser, compression, multer). The
   middleware gets `req`/`res` and calls `next`. The spike bridges a response whose
   `setHeader`/`getHeader`/`removeHeader` go to Rust, which is enough for helmet. cookie-parser
   writes `req.cookies` that the handler reads later, compression wraps `res.write`/`end` as
   a stream, and multer parses the body stream. Each needs a larger slice of Node's
   `http.IncomingMessage`/`ServerResponse` modelled on Rust's request, and the two kept in
   sync.
3. **Decorators and metadata from a package** (class-validator-like libraries,
   `@nestjs/swagger`). Their code runs when the application's classes are defined, and they
   read back `reflect-metadata` from those classes. Here the application's classes are
   LIR, not objects in the engine, so this kind of package needs the application's classes
   to exist in the engine too. That is the next option, not interop.
4. **Packages that own I/O** (TypeORM, Prisma, pg, ioredis, bullmq, nodemailer, the AWS
   SDK, axios, undici, ws). They need Node's `net`, `tls`, `dns`, `fs`, `http`, timers and
   an event loop that the engine shares with the host. No embedded engine has any of that.

## Method

All of it is in [spikes/js-interop](../../spikes/js-interop/README.md);
`scripts/reproduce.sh` reruns everything.

- **Engines**: QuickJS-ng through rquickjs 0.15.0 (C interpreter, no JIT); Boa 0.22.0
  (pure Rust interpreter, with its `annex-b` feature because uuid calls `unescape`); V8
  through the `v8` crate 158.1.0 (rusty_v8, Deno's binding: Node's engine with JIT, none
  of Node). deno_core was not tried separately. It is V8 plus an op system and an ES
  module loader. Node compatibility would come from Deno's `deno_node` extension, which
  is in effect Deno, and that is the "embed a whole runtime" option. The engine-less
  control `none` is the same Rust host and server with canned answers.
- **Loading packages**: `js/build.mjs` bundles one entry file and its packages with
  esbuild 0.28 into one classic script of 734 kB (zod is 454 kB of it), with the browser
  conditions. ESM and CommonJS are both resolved at build time, so the engines need no
  module loader. Node built-ins map to npm polyfills (buffer, events, util,
  stream-browserify, process) and to two hand-written shims: a `crypto` (KeyObject,
  createSecretKey, createHmac, createHash, randomBytes, timingSafeEqual, over npm's
  create-hash/create-hmac/randombytes) and `util/types`. `js/prelude.js` adds what the
  host provides: random bytes, the response-header functions, `setTimeout` as a microtask
  (enough here, NOT Node's timers) and a UTF-8 `TextEncoder`/`TextDecoder`.
- **Packages**: zod 4.6.7, uuid 14.0.3, bcryptjs 3.0.3, jsonwebtoken 9.0.3, jose 6.3.1,
  helmet 9.0.0. These are among the most-blocking packages in the corpus (zod 17 apps,
  helmet 16, uuid 11, bcryptjs, jsonwebtoken and jose 7 each).
- **Values both ways**: the Rust host turns JSON values into engine values and back
  (QuickJS and V8 value by value by hand, Boa with its own `from_json`/`to_json`); with
  `SPIKE_BOUNDARY=json` they cross as JSON text instead. JavaScript calls back into Rust
  for random bytes, response headers and, with `SPIKE_HOST_CRYPTO=1`, HMAC (Rust `hmac` +
  `sha2`).
- **Differential check**: `js/cases.json`, 35 calls (valid and invalid zod input,
  Unicode, bcrypt hashes with fixed salts, JWTs with fixed `iat` signed, verified, expired
  and not yet valid, helmet's headers, the routes' bodies). Each case runs on Node with
  the packages unbundled and Node's real built-ins (the reference), on Node running the
  engines' bundle, and in each engine. Results are compared as JSON text with the key
  order kept.
- **The Node baselines**: `nest-app/` is the same two routes with the same packages as a
  NestJS 12.6.3 app (`app.use(helmet())`, zod in the controller,
  `BadRequestException` with zod's messages). It runs as `node dist/main.js` and as a Node
  SEA: esbuild bundles it into one CJS file (`--keep-names`), then
  `node --build-sea` with `useCodeCache` and an ad hoc signature. Both use the official
  Node 26.13.0 binary, because Homebrew's Node is built without SEA support.
- **The servers**: the spike host is a hyper server with one engine per worker thread
  (one per core by default, `1w` = one thread). helmet runs on every request,
  `POST /users` validates with zod and derives a uuid v5, and `GET /token` signs a JWT. Before
  the load test, every server answers `GET /token`, a valid `POST /users` and an invalid
  one, and status, `content-type`, body and the helmet headers are compared with the Nest
  app's.
- **Measures** (`scripts/measure.mjs`, the same method as [bench/](../../bench/README.md)):
  file sizes; per-call time across the boundary (one warm-up batch, then the median of 7
  batches); engine start in process; server start as spawn to the first good response,
  10 launches after one discarded; idle RSS 500 ms after ready; load with oha, 50
  connections, keep-alive, 2 s warm-up and 5 s measured, 3 repeats on a fresh server each
  time, server order rotated, with peak RSS and server CPU. `scripts/scan.mjs` does the
  static scan described with its results.

## Results

The tables below are from
[results/tables.md](../../spikes/js-interop/results/tables.md), generated from
[measure.json](../../spikes/js-interop/results/measure.json) and
[scan.json](../../spikes/js-interop/results/scan.json).

### Size

| build | file | over the control |
| --- | ---: | ---: |
| control: the host and server, no engine, no bundle | 1.10 MB | |
| QuickJS + the 734 kB bundle | 3.00 MB | +1.90 MB |
| Boa + the bundle | 11.90 MB | +10.80 MB |
| V8 + the bundle | 45.37 MB | +44.27 MB |
| Node SEA (node binary + one 2.3 MB bundled `main.cjs`) | 148.19 MB | |
| plain Node: node binary + `dist` + production `node_modules` | 179.42 MB | (147.35 + 32.06 MB) |

For scale, a nest-ultrafast engine-mode app is 2.78 to 2.83 MB today
([architecture.md](../architecture.md#numbers)). QuickJS would make it 1.7 times as
large, V8 17 times. The JavaScript grows with every package bundled.

### Correctness

| runtime | `js/cases.json` equal to Node | the one that differs |
| --- | ---: | --- |
| Node running the engines' bundle | 34/35 | jose: `structuredClone is not defined` |
| QuickJS | 34/35 | jose: same |
| Boa | 34/35 | jose: same |
| V8 | 34/35 | jose: same |

Every engine server, with one thread or one per core, answered `GET /token`, a valid
`POST /users` (201) and an invalid one (400, zod's messages) with the same status,
`content-type`, body bytes and 12 helmet headers as the Nest app on Node and as Node SEA.
So where the package's code runs, interop gives the package's own answer, not a
reimplementation of it. Every difference comes from what the engine lacks. jose's browser
build needs `structuredClone` and then WebCrypto's async `crypto.subtle`, and none of the
engines has either. Bundled into Node's `vm` context (bare V8) it fails the same way, which
shows the gap is in the environment, not in the engines.

What each engine provides by itself, before the prelude (a `—` is missing):

| global | QuickJS | Boa | V8 (crate) |
| --- | :---: | :---: | :---: |
| `require`, `process`, `Buffer`, any Node built-in | — | — | — |
| `setTimeout`, `setImmediate`, `structuredClone`, `TextEncoder`, `URL`, `fetch`, `crypto`, `AbortController` | — | — | — |
| `queueMicrotask`, `performance`, `atob`/`btoa` | yes | — | — |
| `Intl`, `WebAssembly`, `console` (prints nowhere) | — | — | yes |

### Speed per call

Median per call including the conversion of the arguments and the result (for Node, a
JSON parse and stringify, which is what a host boundary costs there):

| call | Node | Node, the bundle | QuickJS | Boa | V8 |
| --- | ---: | ---: | ---: | ---: | ---: |
| echo a string | 98 ns | 97 ns | 180 ns | 475 ns | 192 ns |
| echo a small object | 770 ns | 759 ns | 2.1 µs | 5.3 µs | 2.1 µs |
| zod parse, valid | 0.6 µs | 2.7 µs | 7.1 µs | 48.4 µs | 1.6 µs |
| zod parse, 4 issues | 4.9 µs | 8.5 µs | 30.1 µs | 191.2 µs | 7.6 µs |
| uuid v5 | 2.4 µs | 11.0 µs | 36.6 µs | 181.8 µs | 2.5 µs |
| jsonwebtoken sign HS256 | 14.9 µs | 27.5 µs | 271.4 µs | 1.33 ms | 11.8 µs |
| helmet middleware | 2.1 µs | 6.6 µs | 7.7 µs | 21.9 µs | 3.2 µs |
| bcryptjs hash, cost 4 | 1.28 ms | 1.18 ms | 24.25 ms | 139.7 ms | 0.83 ms |

- The boundary itself is cheap: 0.1 to 0.5 µs for a string and 2 to 5 µs for a small
  object, against microseconds to milliseconds of package work. Sending values as JSON
  text instead (`SPIKE_BOUNDARY=json`) helped V8 slightly (1.7 µs for the object) and
  made QuickJS and Boa slower (4.3 and 24.5 µs).
- The engine is the cost. QuickJS runs package code 4 to 19 times slower than Node.
  Boa runs it 10 to 110 times slower. V8 runs the bundled code faster than Node runs
  the same bundle (0.23 to 0.89 of its time). Against plain Node it is mixed, 0.65 to 2.7
  times Node's time: a valid zod parse takes 2.7 times as long (1.6 against 0.6 µs), zod
  with issues and helmet about 1.5 times, uuid the same, and jsonwebtoken and bcryptjs
  ran faster than on Node (not investigated).
- Shims cost on top. jsonwebtoken's HMAC in JavaScript (sha.js) takes 271 µs on QuickJS.
  Computed in Rust (`SPIKE_HOST_CRYPTO=1`) it takes 113 µs (Boa 1.33 ms to 391 µs, V8
  11.8 to 9.2 µs). A product would have to supply each Node built-in natively to get
  that, which means reimplementing Node's API in Rust module by module and difftesting it.

### Start and memory

| | in-process engine start (create, evaluate the 734 kB bundle) | server ready after spawn | idle RSS |
| --- | ---: | ---: | ---: |
| Node, `node dist/main.js` | | 176 ms | 112 MiB |
| Node SEA | | 118 ms | 96 MiB |
| control, no engine | | 6.5 ms | 2.7 MiB |
| QuickJS, 1 thread / 10 threads | 25.8 ms | 57 / 66 ms | 17 / 118 MiB |
| Boa, 1 / 10 | 164.5 ms | 199 / 401 ms | 104 / 872 MiB |
| V8, 1 / 10 | 18.3 ms | 23 / 57 ms | 33 / 162 MiB |

Every engine instance carries its own heap with the whole bundle in it: over the control,
QuickJS 11 to 14 MiB, V8 16 to 30 MiB and Boa 87 to 101 MiB per instance (from the
10-thread and 1-thread rows). In nest-ultrafast's runtime,
JavaScript runs one thread at a time (the realm lock), so one instance would be enough,
at the price of package code running on one core.

### Load

Requests per second, median of 3 (lowest to highest), with p99 latency, peak RSS and
the CPU the server used:

| server | `GET /token` (jsonwebtoken + helmet) | p99 | `POST /users` (zod + uuid + helmet) | p99 | peak RSS | cores |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Node | 23,127 (16,065 to 27,838) | 5.4 ms | 29,581 (20,332 to 33,427) | 3.7 ms | 156 to 158 MiB | 1.0 |
| Node SEA | 15,172 (14,062 to 21,266) | 8.8 ms | 17,463 (10,575 to 25,180) | 7.2 ms | 160 to 187 MiB | 1.0 |
| QuickJS, 1 thread | 2,587 (1,647 to 2,843) | 29.2 ms | 14,596 (13,140 to 15,452) | 9.3 ms | 21 MiB | 1.0 |
| QuickJS, 10 threads | 6,238 (5,784 to 7,733) | 38.6 ms | 32,805 (18,726 to 35,161) | 5.7 ms | 145 to 148 MiB | 3.7 |
| Boa, 1 thread | 704 (691 to 735) | 83.4 ms | 4,300 (3,835 to 5,048) | 31.6 ms | 103 to 108 MiB | 1.0 |
| Boa, 10 threads | 1,734 (1,678 to 2,279) | 66.6 ms | 10,776 (10,279 to 10,799) | 16.2 ms | 893 to 938 MiB | 5.0 |
| V8, 1 thread | 26,310 (25,398 to 27,547) | 3.3 ms | 40,801 (31,651 to 41,439) | 3.4 ms | 50 to 51 MiB | 1.0 |
| V8, 10 threads | 55,269 (52,962 to 56,901) | 2.6 ms | 75,833 (70,283 to 80,479) | 2.0 ms | 251 to 263 MiB | 3.4 to 4.1 |
| control, 1 thread | 64,593 | 1.5 ms | 64,107 | 1.8 ms | 4 MiB | 1.0 |
| control, 10 threads | 113,906 | 2.6 ms | 109,132 | 2.4 ms | 5 MiB | 2.5 to 2.7 |

Per core, V8 serves 1.1 to 1.4 times Node's requests. QuickJS serves 0.11 of Node on the
JWT route and 0.49 on the validation route, and Boa 0.03 and 0.15. The control shows what
the Rust host costs without the package code.

The SEA row is lower than plain Node's, but that is the noise. In an interleaved A/B right
after (`scripts/ab-sea.mjs`, 4 rounds, `GET /token`,
[results/ab-sea.json](../../spikes/js-interop/results/ab-sea.json)), Node gave 16,508 to
33,597 req/s (median 23,745) and SEA 17,353 to 23,426 (median 22,103). SEA runs the same
binary on the same code; only the loading differs.

### What the corpus's packages need

`scripts/scan.mjs` takes each package from the real apps' installs
(then `corpus/.cache/real`; since M15 the cache lives outside the repository, see
[corpus/real/README.md](../../corpus/real/README.md#cache-outside-the-repository)) and bundles `import * as m from '<pkg>'` with esbuild twice. The
node build uses Node's resolution. The browser build uses the browser conditions and
fields an engine bundle would pick. The metafile shows which Node built-ins are still
imported. Classes: **pure** (no built-in), **shims** (only built-ins with pure-JS
replacements: buffer, events, util, stream, path, url, zlib, ...), **crypto** (also
`crypto`; the spike shows hashes and HMACs can be shimmed, but not keys or signatures),
**host** (sockets, files, processes, threads or other runtime services) and **native**
(a native addon).

The 40 packages that block the most apps (table (a3)): node build: pure 8, crypto 5,
host 24, native 2, does not bundle 1. Browser build: pure 18, shims 2, crypto 4, host 13,
native 2, does not bundle 1. The browser builds look better, but several of them only
trade Node's `http` for `fetch`, `crypto.subtle` or `AbortController` (axios, stripe,
the AWS SDK), which the engines lack just as much. Host or native even in the browser
build: nodemailer, ioredis, pg, bullmq, `@prisma/adapter-pg`, google-auth-library,
undici, multer, compression, archiver, cron, `@fastify/multipart`, dotenv (`fs`), bcrypt
and argon2 (native), and `@prisma/client` (does not bundle without its generated client).
The full table is in [results/tables.md](../../spikes/js-interop/results/tables.md).
Across the 40, the built-ins used most are crypto (25 packages), util (22), fs (21),
stream (20), path (17), events and os (16), buffer (12), and http, net and zlib (11 each).

All 410 (a3) packages of the 41 measured apps (browser build where it bundles, else the
node build): pure 217, shims 25, crypto 22, **host 120**, **native 5**, does not bundle 16,
not installed 5. Per app:

- apps whose every (a3) package is pure, shims or crypto: **1 of 41** (e-invoice-eu);
- host or native (a3) packages per app: median **6**. Seven apps miss by one package
  (currencyinfo: adamant-api; dx-desk: pg; goat-it-api: mongoose; kan:
  rate-limiter-flexible; lemuria: better-sqlite3; siftgate: undici; veganify-api: redis).
  vela-server has one host package too (compression) and one that does not bundle.

The scan is static, so it errs both ways. A `require('fs')` on a path the app never takes
counts as needed. A browser build counted as pure may still call `fetch`, which the
engine would need from the host.

## What works, what does not

Works, in all three engines:

- real package code (pure, or with shims), CommonJS and ESM alike once bundled;
- values both ways: arguments, results, objects, arrays, Unicode strings, errors as
  values, a promise drained to its result;
- JavaScript calling back into Rust (headers, random bytes, HMAC);
- Express middleware on a response bridged to Rust, when it only sets headers;
- equal results to Node for everything except where an API is missing.

Does not work, or only with work that grows with every package:

- any Node built-in without a shim. The five packages needed nine, and the corpus needs
  `fs`, `net`, `tls`, `http`, `dns` and `child_process` (sockets and files, an event
  loop shared with the host's);
- Web APIs: WebCrypto (`crypto.subtle`), `structuredClone`, `fetch`, `URL`,
  `AbortController` and real timers (the spike's `setTimeout` ignores the delay);
- native addons (bcrypt, argon2, better-sqlite3, Prisma's engines);
- packages that act on the application's classes (decorators, metadata) or on the full
  `req`/`res` objects;
- loading `node_modules` at run time: the spike bundles at build time, and a run-time
  loader would need Node's resolution algorithm and the CommonJS wrapper in the host;
- the native backend (`--native`) would need the same engine linked into every app crate.

## Architecture options

| | drop-in reach | single binary | speed and memory | byte-exact vs real Nest |
| --- | --- | --- | --- | --- |
| **A. Per-package interop at the IR boundary** (leaf calls into an embedded engine; Rust keeps HTTP, DI and the app's code) | only pure and shimmable packages: removes some blockers, gets 1 of 41 apps past its npm packages; nothing that does I/O | yes: +1.9 MB (QuickJS) or +44 MB (V8) | the app stays native; package calls 4 to 19 times slower (QuickJS) or 0.65 to 2.7 times plain Node's time (V8); +11 to 14 MiB (QuickJS) or 16 to 30 MiB (V8) per engine instance | the package's own code, but every shim is a reimplementation to difftest, and copied values lose JavaScript identity across the boundary |
| **B. All JavaScript in an embedded engine, Rust for HTTP/DI** (Nest, Express and the app run in the engine) | as far as the Node-compatible API layer goes, which means a Node reimplementation the size of Deno, Bun or LLRT | yes, at 45 MB plus that layer (V8) | V8: near Node; QuickJS: well below Node (see the load table) | no closed subset any more: Nest's code runs instead of being reproduced, and the gaps in the compatibility layer show only at run time, not as located diagnostics |
| **C. Node SEA, or SEA plus a Rust sidecar** | everything Node runs; native addons need files next to the binary | SEA: one 148 MB file; a sidecar adds a second process | Node's: 118 to 176 ms start, about 100 MiB idle; a sidecar splits one app's state (DI singletons, caches) between two runtimes | it is Node, so exact. A sidecar is not drop-in: routes behave differently depending on which side serves them |
| **D. Status quo**: translate a closed subset, reproduce packages one by one | grows slowly (corpus at 1012db9: no app at zero blockers before about the 100th fix) | 2.8 MB | 8 ms start, 7 MiB idle, 0.84 to 1.55 times Node's throughput ([the 2026-12-13 benchmark](../history/measurements.md#the-2026-12-13-benchmark-without-a-database)) | difftested, located diagnostics for everything else |

Two facts decide between them. First, an embedded engine is only an ECMAScript
interpreter. Everything that makes a NestJS app run (Node's I/O, timers, crypto, the event
loop) has to come from somewhere, and reach grows only as far as that layer is
reimplemented. Second, the only engine that does not cost speed (V8) costs size, and with
it nest-ultrafast's binary would already be a third of the way to a SEA's 148 MB while
still running nothing that does I/O.

## Recommendation

**Do not make JS interop the next milestone.**

1. **It does not reach the apps.** Leaf-call interop (A) runs the packages that are pure
   or shimmable, and that covers every npm package of 1 app in 41. The median app also
   calls 6 packages that need sockets, files or a native addon. Reaching those means
   reimplementing Node's I/O API (B), a project the size of Deno or Bun. Its result would
   be a slower or larger Node, plus a new class of run-time differences from real Nest.
2. **The engine that is cheap is slow, and the engine that is fast is big.** QuickJS (+1.9
   MB) serves 0.11 to 0.49 of Node's requests per core on package-heavy routes. V8 serves
   1.1 to 1.4 times Node's requests per core (per call up to 2.7 times slower than plain
   Node) but adds 44 MB and none of Node. Boa is out on both counts.
3. **It weakens what makes the product different.** nest-ultrafast's promise is a closed
   subset that is byte-exact with real Nest, with a located diagnostic for everything
   else. A foreign call's result is the package's own, but the shims under it are a new
   reimplementation surface, values crossing the boundary lose JavaScript identity, and
   gaps (jose's WebCrypto here) show at run time unless the build rejects them up front.
4. **"Just ship Node" already exists and is complete.** A Node SEA is one 148 MB file that
   runs every package, starts in 118 to 176 ms and idles at about 100 MiB. An interop
   heavy enough to match its reach would end up close to it in size. nest-ultrafast's
   value is the opposite corner: 2.8 MB, 8 ms, 7 MiB and 0.84 to 1.55 times Node's
   throughput. Only translation reaches that corner.

What to do instead:

- **Keep translating** and spend the next milestones on core features and the packages
  with the best ratio. The cheap core fixes this run already makes (TypeScript 5
  tsconfigs, bootstrap forms) are the right kind of work.
- For users who want "any NestJS app as one file" today, document Node SEA (or `bun
  build --compile`, `deno compile`) as a separate tool, not as a mode. A silent fallback
  to Node would break the "never a silently different answer" rule, and an explicit one
  is just packaging that does not need nest-ultrafast.

If the owner still wants interop, the smallest milestone that pays something is
**A with QuickJS, for pure packages only**. Every other import stays a located `NU0010`,
decided at build time by the same classification as `scripts/scan.mjs`. Estimated scope
(not measured), about the size of M6's engine mode:

- frontend: classify the imports, bundle the allowed packages with esbuild into the
  payload, describe each call (import binding, arguments) in the IR, and reject what the
  boundary cannot carry (functions, class instances, callbacks into application code);
- LIR and both backends: a `CallForeign` operation (a `LIR_VERSION` bump) in the VM and
  the native printer, with the engine in the runtime crate;
- runtime: `Value` to engine and back (copies), a thrown error as a JavaScript exception,
  a returned promise bridged into the runtime's microtask queue, one engine instance
  under the realm lock, a stack and memory limit;
- shims: only what pure packages need. Every shim is difftested against Node the way
  `runtime/tests/js_semantics.rs` is;
- difftest apps per package (zod, uuid, js-yaml, lodash, luxon, ...), in both modes.

Middleware bridging (cookie-parser, compression, multer), WebCrypto, timers, package
decorators and anything that does I/O are outside that milestone. Expect it to remove a
few blockers per app and to get almost no app to build, for the reasons above.

## Noise

Other agents' builds and tests ran throughout. The 1-minute load average was 3 to 21 on
10 cores during the load test, and each run's figure is stored in `measure.json`
(`loadRaw`). The lowest repeat of a load result was up to 58% below the highest (Node SEA
`POST /users`: 10,575 to 25,180). Per-call, engine-start and server-start numbers are medians of several runs
and moved much less. The conclusions rest on gaps of 2 to 100 times, well above the noise.
The SEA-versus-Node gap in the load table does not hold up (see the A/B).

## What the spike did not do

- It did not wire an engine into a copy of nest-ultrafast's runtime for a difftest route.
  The spike's own hyper host measures the engine side of such a route. The conversion
  from the runtime's `Value` (shared, mutable arrays and objects, class instances) is
  not measured, and would cost about what the spike's JSON-value conversion costs.
- It did not try deno_core with Deno's Node-compatibility extensions. That is option B
  with V8 and would mean embedding most of Deno.
- It did not try other engines (Hermes, JavaScriptCore, SpiderMonkey, LLRT's QuickJS
  build). They change the size and speed trade-off but not the missing Node API.
