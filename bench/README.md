# Benchmark: Node vs native vs engine

`bench/run.mjs` measures the same NestJS apps three ways, on the same machine, with the same
routes and the same load:

| Build | What runs | How it is built |
|---|---|---|
| **node** | real Nest on Node.js: `node dist/main.js` | the app's own `tsc -p tsconfig.build.json` |
| **native** | `--out` of `nest-ultrafast build --native` | Rust printed from the program, compiled by cargo (release) |
| **engine** | `--out` of `nest-ultrafast build` (the default) | the program attached to the prebuilt release engine, no cargo |

For each app it records build time, binary size, startup time to the first good response,
idle RSS, and, under a fixed number of connections, throughput, p50/p99 latency, peak RSS
and the CPU the server used. Results: [below](#results); raw runs in [results/](results/).

## Running it

```sh
cargo install oha --version 1.17.0 --locked   # the load generator, once
npm ci                                        # the root workspace: Nest and TypeScript
node corpus/run.mjs --app 01-cats-app --mode engine   # once: fetches and installs the corpus app
node bench/run.mjs                            # about 12 minutes
```

The last line is the benchmark. The corpus line is needed once, for 01-cats-app's sources
and `node_modules` in `corpus/.cache`; it also re-records that app in
`corpus/results.json`, which can be restored with `git checkout corpus/results.json`. The
benchmark needs Rust (for the `--native` builds and for the CLI and engine), Node.js >= 22
and a free port 4300. Options:

| Option | Effect |
|---|---|
| `--quick` | 1 repeat, 1 s warm-up + 2 s loads, 3 startups: checks that the harness works (2 to 3 minutes) |
| `--apps a,b` | only these apps of `config.json` |
| `--repeats N` | N load repeats instead of `config.json`'s 3 |
| `--work DIR` | work directory (default `$TMPDIR/nest-ultrafast-bench`, deleted first and at the end) |
| `--keep-work` | keep the work directory (the builds and binaries) |
| `--out FILE` | results file (default `bench/results/<date>-<revision>.json`, plus the same name `.md`) |

The harness stops with an error, and writes no results, when a route answers differently in
one build, when a response under load has another status than the configured one or a
connection error, when a server exits, or when the port is taken.

## Method

**What is measured is HEAD, built on its own.** The harness exports the committed HEAD with
`git archive` into the work directory (uncommitted changes are not measured; the results
record `dirty: true` if there were any in `crates/`, `frontend/` or `difftest/`), links the
checkout's root `node_modules` there, and builds the CLI and the engine in release mode with
`--locked`. Builds of the checkout that run at the same time cannot change what is
measured. The difftest apps are those of the exported tree; the corpus app is copied from
`corpus/.cache` (without `node_modules`, `dist`, `.nest-ultrafast`) with its `node_modules`
linked. Every build of every app is written to the work directory.

**Apps and routes** (`config.json`). Each route is sent byte for byte the same to the three
builds; `status` is what every response must have.

| App | Route | Status | What it exercises |
|---|---|---|---|
| hello-world (difftest) | `GET /` | 200 | a string, the smallest handler |
| | `GET /info` | 200 | a JSON object |
| params (difftest) | `GET /users/42/posts/7` | 200 | `@Param()`, `@Param('postId', ParseIntPipe)`, a JSON result |
| | `POST /body` (137-byte JSON) | 201 | JSON body parsing and `@Body()` echo |
| pipeline (difftest) | `GET /items` | 200 | a global guard instance, `APP_GUARD`, a class guard, `APP_INTERCEPTOR`, a global and a class interceptor, `Reflector` metadata |
| | `POST /items` as admin, invalid body | 400 | the same guards, then `ValidationPipe` with class-validator rules: every message |
| 01-cats-app (corpus) | `GET /cats/1` | 200 | the sample's own `ParseIntPipe`, `TransformInterceptor`, `LoggingInterceptor` (logs) |
| | `POST /cats` (valid body) | 403 | the sample's `RolesGuard` refusing: an exception rendered by Nest |

01-cats-app is the nestjs/nest sample at the corpus commit with **two edits**, applied to
the copy only and printed by the run: `app.listen(3000)` becomes
`app.listen(process.env.PORT ?? 3000)` (the sample's fixed port 3000 would collide with
other runs; 4300 is used), and `"node"` is added to its tsconfig `types` so that `process`
type-checks (the sample's own `@types/node`). All three builds get the same edited source.

**Correctness first.** Before anything is measured, each build is started once and every
route sent to it; status, `content-type` and body must equal Node's. (The full differential
test, `difftest/` and `corpus/`, compares every header and many more cases.)

**Build time.** `tsc` (Node), engine build and native rebuild: median of 3. Native cold: one
build with no `.nest-ultrafast/` (cargo compiles the runtime and its dependencies into the
app's own target directory). Native rebuild: the generated `main.rs` is deleted and the
build run again, so cargo compiles the app crate only, with the dependencies cached: the cost
of a rebuild after a source change. Engine and native builds include the frontend (the
TypeScript type checker). The one-time build of the CLI and the engine
is reported separately: it is not per app, and the engine will be shipped prebuilt.

**Startup and idle RSS.** Ready time is from `spawn` to the first response with the
expected status on the app's first route (polled every millisecond on a new connection).
One launch per build is discarded first: on macOS the first exec of a freshly written,
re-signed binary can take about 270 ms longer (seen on this machine). Then 10 launches per
build, the three builds interleaved; RSS (`ps -o rss`) 500 ms after ready.

**Load.** [oha](https://github.com/hatoo/oha) 1.17.0, a multi-threaded Rust load generator
with exact latencies: 50 connections, HTTP/1.1 keep-alive, closed loop (each connection
sends its next request when the last answer arrives), 2 s warm-up then 5 s measured, `-w`
(requests in flight at the deadline are waited for, not counted as errors). Every route
runs 3 times per build, each time on a fresh server; the order of the three builds rotates
between repeats. During the measured 5 s the server's RSS is sampled every 100 ms (peak
reported) and its CPU time read before and after (`server CPU cores`: 1.00 is one core
busy all the time).

**Same environment for all three.** Same working directory, same environment
(`PORT=4300`, `NO_COLOR=1`, no `NODE_ENV`, as in difftest), stdout to `/dev/null` (some routes
log every request), the load generator on the same machine. Tables give the
**median (min-max)** over the repeats or launches; every single run is in the JSON with the
1-minute load average when it started.

## Results

One full run: [results/2026-12-13-1f3fc26.json](results/2026-12-13-1f3fc26.json) (raw) and
[.md](results/2026-12-13-1f3fc26.md), produced by `node bench/run.mjs` at revision `1f3fc26`
(`dirty: false`).

| Environment | |
|---|---|
| Machine | Apple M5 (4 performance + 6 efficiency cores), 32 GiB, macOS 27.2.1 (Darwin 27.2.0, arm64) |
| Node.js | v24.21.0 (the version `corpus/results.json` was recorded with; CI uses 22) |
| Nest | difftest apps: NestJS 12.6.3 on Express 5; 01-cats-app: its own lockfile (NestJS 12.6.2) |
| Rust | rustc 1.98.1, release profile, `strip = true` |
| Load generator | oha 1.17.0 on the same machine |
| Other load | 1-minute load average 4.1 at the start, 2.4 to 6.2 during the runs (other agents were building and testing) |

Load: 50 connections, 2 s warm-up, 5 s measured, 3 repeats (fresh server each); median (min-max). Startup: 10 launches per build after one discarded.

### Throughput and latency

| App | Route | Build | req/s | p50 ms | p99 ms | peak RSS MiB | server CPU cores |
| --- | --- | --- | ---: | ---: | ---: | ---: | ---: |
| hello-world | GET / (string) | node | 60,986 (60,477-91,948) | 0.512 (0.505-0.515) | 1.886 (1.032-1.910) | 138.3 (137.6-141.2) | 1.01 |
| hello-world | GET / (string) | native | 94,703 (94,309-97,247) | 0.515 (0.501-0.515) | 1.048 (1.033-1.067) | 4.8 (4.8-4.8) | 2.63 |
| hello-world | GET / (string) | engine | 88,783 (86,266-91,995) | 0.551 (0.531-0.569) | 1.117 (1.083-1.131) | 8.3 (8.3-8.5) | 2.46 |
| hello-world | GET /info (JSON object) | node | 55,329 (54,540-77,069) | 0.592 (0.584-0.601) | 2.083 (1.772-2.166) | 133.2 (133.1-133.2) | 1.01 |
| hello-world | GET /info (JSON object) | native | 70,122 (69,582-73,741) | 0.693 (0.667-0.700) | 1.484 (1.356-1.492) | 4.8 (4.8-4.8) | 2.08 |
| hello-world | GET /info (JSON object) | engine | 70,362 (69,559-73,542) | 0.688 (0.667-0.698) | 1.523 (1.390-1.525) | 8.3 (8.3-8.3) | 2.05 |
| params | GET /users/:id/posts/:postId (@Param, ParseIntPipe) | node | 53,931 (53,647-68,196) | 0.619 (0.609-0.624) | 2.165 (2.039-2.194) | 149.3 (149.2-151.4) | 1.01 |
| params | GET /users/:id/posts/:postId (@Param, ParseIntPipe) | native | 63,232 (62,882-66,015) | 0.763 (0.739-0.770) | 1.744 (1.633-1.749) | 4.9 (4.8-4.9) | 1.94 |
| params | GET /users/:id/posts/:postId (@Param, ParseIntPipe) | engine | 62,984 (62,712-65,195) | 0.767 (0.747-0.770) | 1.764 (1.665-1.769) | 8.6 (8.5-8.7) | 1.94 |
| params | POST /body (JSON body echo) | node | 47,467 (47,010-53,636) | 0.742 (0.728-0.743) | 2.428 (2.398-2.477) | 139.0 (138.5-139.1) | 1.01 |
| params | POST /body (JSON body echo) | native | 69,945 (69,331-70,499) | 0.692 (0.688-0.698) | 1.482 (1.481-1.642) | 5.0 (5.0-5.0) | 2.63 |
| params | POST /body (JSON body echo) | engine | 69,978 (68,835-70,497) | 0.698 (0.691-0.710) | 1.485 (1.478-1.517) | 8.5 (8.5-8.7) | 2.61 |
| pipeline | GET /items (3 guards, 3 interceptors) | node | 42,731 (41,606-43,003) | 0.843 (0.834-0.849) | 3.297 (2.821-3.347) | 350.0 (349.3-352.2) | 1.03 |
| pipeline | GET /items (3 guards, 3 interceptors) | native | 41,589 (41,340-41,774) | 1.122 (1.118-1.130) | 2.763 (2.753-2.772) | 105.6 (105.3-105.7) | 1.39 |
| pipeline | GET /items (3 guards, 3 interceptors) | engine | 35,791 (34,998-36,354) | 1.345 (1.314-1.381) | 3.093 (3.067-3.105) | 95.7 (93.6-96.6) | 1.33 |
| pipeline | POST /items (admin, ValidationPipe 400) | node | 27,877 (27,333-27,968) | 1.596 (1.590-1.601) | 4.114 (3.968-4.287) | 320.2 (319.3-327.7) | 1.04 |
| pipeline | POST /items (admin, ValidationPipe 400) | native | 28,611 (28,585-28,739) | 1.679 (1.666-1.680) | 3.934 (3.904-3.949) | 57.8 (57.7-57.9) | 1.45 |
| pipeline | POST /items (admin, ValidationPipe 400) | engine | 27,065 (26,525-27,200) | 1.776 (1.761-1.798) | 4.171 (4.166-4.318) | 58.5 (57.5-58.9) | 1.42 |
| 01-cats-app | GET /cats/:id (custom ParseIntPipe, 2 interceptors) | node | 40,831 (40,552-40,874) | 0.952 (0.944-0.960) | 2.890 (2.846-2.905) | 158.0 (157.6-159.0) | 1.01 |
| 01-cats-app | GET /cats/:id (custom ParseIntPipe, 2 interceptors) | native | 45,894 (45,542-46,146) | 0.990 (0.983-0.999) | 2.547 (2.518-2.687) | 4.7 (4.6-4.8) | 1.50 |
| 01-cats-app | GET /cats/:id (custom ParseIntPipe, 2 interceptors) | engine | 42,972 (42,737-43,416) | 1.075 (1.056-1.078) | 2.743 (2.736-2.759) | 8.4 (8.4-8.5) | 1.41 |
| 01-cats-app | POST /cats (RolesGuard 403) | node | 45,047 (44,637-45,220) | 0.796 (0.796-0.796) | 2.586 (2.561-2.601) | 150.8 (150.4-150.9) | 1.01 |
| 01-cats-app | POST /cats (RolesGuard 403) | native | 62,837 (60,079-63,179) | 0.762 (0.761-0.802) | 1.804 (1.757-1.862) | 4.9 (4.8-5.1) | 2.16 |
| 01-cats-app | POST /cats (RolesGuard 403) | engine | 58,582 (58,433-58,717) | 0.821 (0.820-0.822) | 1.925 (1.923-1.970) | 8.5 (8.5-8.6) | 2.11 |

### Startup and idle memory

| App | Build | ready ms | idle RSS MiB |
| --- | --- | ---: | ---: |
| hello-world | node | 159.8 (139.3-222.1) | 99.4 (98.9-100.0) |
| hello-world | native | 6.9 (5.6-8.5) | 3.0 (3.0-3.0) |
| hello-world | engine | 8.5 (7.9-9.4) | 6.5 (6.5-6.5) |
| params | node | 159.6 (125.6-163.9) | 99.8 (99.2-100.4) |
| params | native | 6.6 (5.8-8.8) | 3.1 (3.1-3.1) |
| params | engine | 9.4 (7.9-16.7) | 6.9 (6.9-7.0) |
| pipeline | node | 188.3 (151.8-225.0) | 106.6 (105.6-107.4) |
| pipeline | native | 6.3 (5.7-11.8) | 3.3 (3.2-3.3) |
| pipeline | engine | 9.3 (7.4-10.7) | 7.1 (7.1-7.1) |
| 01-cats-app | node | 194.1 (160.3-198.8) | 105.0 (104.5-105.9) |
| 01-cats-app | native | 6.0 (5.5-7.5) | 3.1 (3.0-3.1) |
| 01-cats-app | engine | 8.3 (7.8-9.3) | 6.8 (6.7-6.8) |

### Build time and size

| App | tsc (Node) s | engine build s | native cold s | native rebuild s | engine binary MiB (program B) | native binary MiB | Node dist JS KiB |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| hello-world | 0.36 | 0.51 | 8.2 | 0.9 | 2.65 (8250) | 1.35 | 8.6 |
| params | 0.34 | 0.52 | 8.3 | 1.3 | 2.68 (32930) | 1.44 | 25.5 |
| pipeline | 0.39 | 0.57 | 9.3 | 1.6 | 2.70 (53760) | 1.60 | 37.5 |
| 01-cats-app | 0.39 | 0.56 | 7.7 | 1.0 | 2.65 (10393) | 1.46 | 18.2 |

One-time: CLI + engine release build 17.2 s; the engine without a program is 2.66 MiB. Node needs a Node.js installation and node_modules besides dist/ (not counted).

## What the numbers show

Headlines (medians of this run; ratios are to Node on the same route):

- **Startup: 17 to 32 times faster.** Native is ready 6 to 7 ms after `spawn`, engine 8 to
  9 ms, Node 160 to 194 ms. The engine's extra 2 to 3 ms is presumably reading the program
  attached to its own file and decoding it before the app is wired, where the native binary
  has it compiled in (not profiled).
- **Memory: about 15 to 35 times less.** Idle RSS is 3.0 to 3.3 MiB native, 6.5 to 7.1 MiB
  engine, 99 to 107 MiB Node; under load 4.7 to 5.0, 8.3 to 8.6 and 133 to 158 MiB. The engine's
  extra 3.5 MiB most likely comes from carrying the whole runtime and VM, every supported
  package used or not (its file is 2.65 to 2.70 MiB for every app, where the linker keeps
  only what the generated code reaches in a native binary: 1.35 to 1.60 MiB), and from the
  decoded program (not profiled). **pipeline is the exception, by design of the
  app:** its `TraceService` keeps every guard, interceptor and pipe event until `GET
  /trace` takes them, which the load never does, so memory grows with the requests served
  in all three builds (peak 106 native, 96 engine, 350 MiB Node).
- **Throughput: 0.84 to 1.55 times Node's.** Native and engine serve more than
  Node where the request is mostly HTTP, routing, parameters and JSON: 1.17 to 1.55 times
  on hello-world, params and the cats `POST` (refused by the guard), 1.05 to 1.12 times on
  the cats `GET`. On pipeline, where every request runs three guards, three interceptors
  and (for `POST`) the validation of a DTO, native is at Node's level (0.97 and 1.03) and
  engine below it (0.84 on `GET /items`, 0.97 on the `POST`).
- **Why not more, with 10 cores:** the servers use 2.6 cores at most. HTTP parsing, body
  parsing and routing run in parallel on tokio's threads, but the handler, from the pipes
  through the microtasks to the serialization of the result, runs under one lock, the
  realm (`crates/nest-ultrafast-runtime/src/realm.rs`), so that shared services see the
  same one-at-a-time order as on Node's event loop. The more of a request runs inside the
  lock, the closer the server comes to one busy core: 1.3 to 1.5 cores on pipeline and the
  cats `GET`, 1.9 to 2.6 on the other routes. Per CPU core used, Node does more work than
  either binary on pipeline (42.7k req/s on 1.03 cores, against 41.6k on 1.39 native and
  35.8k on 1.33 engine).
- **Engine vs native:** the same where the time goes to the shared runtime (hello-world
  `/info`, both params routes: within 0.5%), 6 to 7% slower on hello-world `GET /`, the cats
  `GET` and the cats `POST`, 14% slower on pipeline `GET /items` and 5% on its `POST`. The
  engine interprets the program in its bytecode VM where the native build runs code that
  rustc compiled; the gap grows with the amount of app code per request (guards,
  interceptors, pipes).
- **Latency:** p99 is lower in both binaries on every route but pipeline's `POST`, where the
  three are within 6% (3.9 to 4.2 ms): 1.0 to 3.1 ms against Node's 1.9 to 3.3 ms. p50 is
  not lower: within 0.05 ms of Node's on hello-world `GET /`, the params `POST` and the cats
  `POST`; 0.04 to 0.18 ms higher on hello-world `/info`, the params `GET`, the cats `GET` and
  the pipeline `POST`; 0.28 (native) and 0.50 ms (engine) higher on pipeline `GET /items`.
  Node's latencies have a long tail: its mean is 8 to 61% above its p50 and its slowest
  request took 13 to 53 ms in every run, where the binaries' mean is 2 to 12% above their
  p50 and their slowest request took 3 to 10 ms in all but two runs (20 and 59 ms). Node
  pauses now and then and every connection waits; that, more than the time per request, is what
  costs it throughput. GC pauses are the likely cause; that is not measured here.
- **Node varies the most.** Node's first repeat on hello-world and params ran 13 to 51%
  faster than its other two (load average 2.4 to 4.3 then, above 5 after); the binaries
  varied by at most 7% on the same routes. A single-threaded server loses more when the
  machine gets busy. The medians are those of the busier state; the ranges show both.
- **Build:** an engine build takes 0.5 to 0.6 s, against 0.3 to 0.4 s for `tsc`, and needs
  no Rust. A native build needs cargo: 7.7 to 9.3 s the
  first time (the runtime and its dependencies are compiled into each app's own target
  directory), 0.9 to 1.6 s after a change to the app.

## What the numbers do not show

- **One machine, shared, local loopback.** Client and server share the 10 cores and the
  memory bus, and other work was running (1-minute load average 2.4 to 6.2 during the run). A
  server with its own cores and a client across a network behave differently; absolute
  numbers will not transfer to another machine, the ratios only roughly.
- **Saturation latency, not service time.** With 50 connections in a closed loop the server
  is always busy, so latency is mostly queueing: about 50 / throughput. It ranks the builds
  like throughput does; it does not show the latency of a single request on an idle server,
  and nothing here is measured at a fixed, lower request rate.
- **Small apps without I/O.** No database, no outgoing HTTP, no files, no large bodies, no
  long-lived services: real apps spend much of their time there, where neither build's
  handler speed matters as much. The routes are a few per app, chosen to cover the request
  pipeline, not a workload mix.
- **Node with default settings.** No cluster mode, no `NODE_ENV=production`, no V8 flags, no
  tuning of Express. Node can use more cores with `cluster` or several processes behind a
  balancer; so could the binaries, but within one process they are bound by the realm lock
  (above). Only one process per build was measured.
- **Short runs.** 5 s per run and 3 runs per route are enough to rank the builds when they
  differ by more than the spread, not to resolve differences of a few percent; where the
  ranges overlap, the table does not say which build is faster.
- **Not the whole size.** Node's column counts the compiled JavaScript only; running it
  also needs a Node.js installation and `node_modules`. The binaries need nothing else.
- **Build times** are of a warm machine with the cargo registry already downloaded, and
  include the TypeScript frontend; the one-time CLI and engine build is not counted per app.

## Files

| File | |
|---|---|
| `run.mjs` | the harness (no dependencies besides Node.js, cargo, git, tar, ps and oha) |
| `config.json` | apps, routes and expected statuses, load settings, repeats, startups, port |
| `results/<date>-<revision>.json` | every raw measurement, the environment and the medians |
| `results/<date>-<revision>.md` | the tables of that run, as printed at the end |
