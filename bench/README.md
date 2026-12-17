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
and the CPU the server used. The default suite runs apps on PostgreSQL (Prisma and
TypeORM); results: [below](#results-the-db-suite), with one chart per metric; raw runs in
[results/](results/). The earlier run without a database is kept
[as history](#earlier-run-the-http-suite-2026-12-13).

## Running it

```sh
cargo install oha --version 1.17.0 --locked   # the load generator, once
npm ci                                        # the root workspace: Nest, Prisma, TypeORM, embedded-postgres
node bench/run.mjs                            # the db suite, about 15 minutes
node bench/charts.mjs bench/results/<date>-<revision>-db.json   # one SVG chart per metric, next to it

node corpus/run.mjs --app 01-cats-app --mode engine   # once, for the http suite only: fetches and installs the corpus app
node bench/run.mjs --suite http               # the earlier suite without a database, about 12 minutes
```

Two suites (`config.json` `suites`): **`db`**, the default, runs three apps that read and
write PostgreSQL through Prisma or TypeORM; **`http`** runs the four apps without a database
that the [2026-12-13 run](#earlier-run-the-http-suite-2026-12-13) measured. The corpus line
is needed once, for 01-cats-app's sources and `node_modules` in `corpus/.cache`; it also
re-records that app in `corpus/results.json`, which can be restored with
`git checkout corpus/results.json`. The benchmark needs Rust (for the `--native` builds
and for the CLI and engine), Node.js >= 22 and a free port 4300; the db suite starts its
own PostgreSQL (no Docker). Options:

| Option | Effect |
|---|---|
| `--suite db\|http` | the suite of `config.json` (default `db`) |
| `--quick` | 1 repeat, 1 s warm-up + 2 s loads, 3 startups: checks that the harness works (3 to 4 minutes) |
| `--apps a,b` | only these apps of the suite (at most one Prisma app per run: they share `node_modules/.prisma/client`) |
| `--repeats N` | N load repeats instead of `config.json`'s 3 |
| `--work DIR` | work directory (default `$TMPDIR/nest-ultrafast-bench`, deleted first and at the end) |
| `--keep-work` | keep the work directory (the builds and binaries) |
| `--out FILE` | results file (default `bench/results/<date>-<revision>[-db].json`, plus the same name `.md`) |

The harness stops with an error, and writes no results, when a route answers differently in
one build, when a response under load has another status than the configured one or a
connection error, when a server exits, or when the port is taken.

`charts.mjs` (no dependencies) reads one results file and writes
`<name>-{startup,idle-rss,load-rss,size,throughput,latency}.svg`: one bar chart per metric,
one bar per build, the medians printed on the bars, on a white background so they read the
same in light and dark page themes.

## Method

**What is measured is HEAD, built on its own.** The harness exports the committed HEAD with
`git archive` into the work directory (uncommitted changes are not measured; the results
record `dirty: true` if there were any in `crates/`, `frontend/` or `difftest/`), links the
checkout's root `node_modules` there, and builds the CLI and the engine in release mode with
`--locked`. Builds of the checkout that run at the same time cannot change what is
measured. The difftest apps are those of the exported tree; the corpus app is copied from
`corpus/.cache` (without `node_modules`, `dist`, `.nest-ultrafast`) with its `node_modules`
linked. Every build of every app is written to the work directory.

**The db suite: apps and routes** (`config.json`). Three difftest apps whose answers, SQL
statements and table contents the differential test already compares with Nest on Node
(NestJS 12.6.3 on Express 5; Prisma 7.10.1 with `@prisma/adapter-pg`, TypeORM 1.1.3 with
`@nestjs/typeorm` 12.0.3, node-pg 8.23.1). Each route is sent byte for byte the same to the
three builds; `status` is what every response must have. The first route of each app is
also its readiness route for the startup measurement: a database read, so "ready" includes
the first query.

| App | Route | Status | What it exercises |
|---|---|---|---|
| orm-prisma-relations | `GET /workspaces/o1/members` | 200 | Prisma `findMany` with `include` of a relation (a join plan) |
| | `GET /boards/1` | 200 | Prisma `findUnique` with a nested project, organization, members and files |
| orm-typeorm-qb | `GET /qb/articles/by-category/1` | 200 | TypeORM query builder, inner join |
| | `GET /qb/blogs/paged` | 200 | query builder, left join, `getManyAndCount` (two statements) |
| orm-typeorm-write | `GET /notes` | 200 | repository `find`, ordered list |
| | `PUT /notes/1/vote` | 200 | `findOneBy` + `save`: a read, then an `UPDATE` in a transaction |
| | `POST /notes` (JSON body) | 201 | `save(create())`: `INSERT ... RETURNING` in a transaction |

`POST /notes` answers with the row's `createdAt`/`updatedAt` (the server's clock): those
two values are masked before the builds' answers are compared, as the difftest case does.

**PostgreSQL.** One PostgreSQL 18.7 server (the root devDependency `embedded-postgres`, as
`difftest/db.mjs` uses) runs on the same machine as the servers and the load generator,
in the work directory, on 127.0.0.1, with `fsync=off`, `TimeZone=UTC`, C locale and the
default `max_connections` of 100. Each app's template database is seeded from
`difftest/cases/<app>.db.json`; every server launch (the check, each startup, each load
run) gets its own `CREATE DATABASE ... TEMPLATE` copy, dropped afterwards, so every build
reads the same rows and every load run starts from the same state (the write routes add
and change rows while they run). The servers connect directly (no recording proxy as in
difftest), with the variables of `difftest/cases/<app>.env.json` (`TZ=UTC`). `fsync=off`
makes writes cheaper than on a durable server, for all three builds alike.

**Connection pools, measured.** The pool is the app's own code, the same in all three
builds: the TypeORM apps set none, so node-pg's default of 10 applies (in the binaries,
the port of node-pg's pool); the Prisma app passes `max` to `PrismaPg`. Before the full
run, a quick run (`--quick --apps orm-prisma-relations,orm-typeorm-qb` at `374c06a`) was
watched from a second connection that read `pg_stat_activity` every 100 ms and kept, per
database copy, the most client connections seen:

| App | Under load (50 oha connections), node / native / engine | After a startup (one request) |
|---|---|---|
| orm-prisma-relations | 10 / 10 / 10 on both routes | 1 (pools open connections on demand) |
| orm-typeorm-qb | 10 / 10 / 10 on both routes | 1 |

So all three builds hold the same 10 connections under load. orm-typeorm-write was not
watched separately; it has the same pool settings as orm-typeorm-qb.

**One edit**, applied to the exported copy only and printed by the run:
orm-prisma-relations' `src/prisma.service.ts` passes `max: 10` instead of `max: 1` to
`PrismaPg`. The difftest app keeps one pooled connection so that its statement log comes
in a stable order; the benchmark uses node-pg's default of 10, as the TypeORM apps do. The
TypeORM apps run unedited.

**Correctness first.** Before anything is measured, each build is started once and every
route sent to it; status, `content-type` and body must equal Node's. (The full differential
test, `difftest/` and `corpus/`, compares every header, the SQL statements, the table
contents afterwards and many more cases.)

**Build time.** `tsc` (Node), engine build and native rebuild: median of 3. Native cold: one
build with no `.nest-ultrafast/` (cargo compiles the runtime and its dependencies into the
app's own target directory; for a Prisma app also Prisma's query compiler). Native rebuild:
the generated `main.rs` is deleted and the build run again, so cargo compiles the app crate
only, with the dependencies cached: the cost of a rebuild after a source change. Engine and
native builds include the frontend (the TypeScript type checker). The one-time build of the
CLI and the engine is reported separately: it is not per app, and the engine is shipped
prebuilt. Before `tsc`, the Prisma app runs `prisma generate`.

**Size.** The engine-mode binary is the prebuilt engine (12.3 MiB since M14 linked Prisma's
query compiler into it, for every app) plus the app's program. The native binary links only
what the generated code reaches, Prisma's crates only into an app that calls Prisma. For
Node, the compiled JavaScript in `dist/` plus the `node_modules` it needs at run time: the
packages the app's `dependencies` reach (their dependencies, non-optional peers and installed
optional dependencies, resolved as Node does), plus the generated Prisma client, each
package directory counted without its nested `node_modules`. A Node.js installation comes on
top and is not counted.

**Startup and idle RSS.** Ready time is from `spawn` to the first response with the
expected status on the app's first route (polled every millisecond on a new connection).
One launch per build is discarded first: on macOS the first exec of a freshly written,
re-signed binary can take about 270 ms longer (seen on this machine). Then 10 launches per
build, the three builds interleaved; RSS (`ps -o rss`) 500 ms after ready.

**Load.** [oha](https://github.com/hatoo/oha) 1.17.0, a multi-threaded Rust load generator
with exact latencies: 50 connections, HTTP/1.1 keep-alive, closed loop (each connection
sends its next request when the last answer arrives), 2 s warm-up then 5 s measured, `-w`
(requests in flight at the deadline are waited for, not counted as errors). Every route
runs 3 times per build, each time on a fresh server with a fresh copy of its database; the
order of the three builds rotates between repeats. During the measured 5 s the server's RSS
is sampled every 100 ms (peak reported; RSS right after the load is recorded too) and its
CPU time read before and after (`server CPU cores`: 1.00 is one core busy all the time).
PostgreSQL's own CPU and memory are not counted in any build's numbers.

**Same environment for all three.** Same working directory, same environment
(`PORT=4300`, `NO_COLOR=1`, no `NODE_ENV`, as in difftest, plus the app's database
variables), stdout to `/dev/null` (some routes log every request), the load generator and
PostgreSQL on the same machine. Tables give the **median (min-max)** over the repeats or
launches; every single run is in the JSON with the 1-minute load average when it started.

**The http suite** (`--suite http`, the 2026-12-13 run) uses the same method without a
database:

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

## Results: the db suite

One full run: [results/2026-12-17-374c06a-db.json](results/2026-12-17-374c06a-db.json) (raw)
and [.md](results/2026-12-17-374c06a-db.md), produced by `node bench/run.mjs` at revision
`374c06a` (`dirty: false`); charts by `node bench/charts.mjs` from that file.

| Environment | |
|---|---|
| Machine | Apple M5 (10 cores: 4 performance + 6 efficiency), 32 GiB, macOS 27.2.1 (Darwin 27.2.0, arm64) |
| Node.js | v26.13.0 (`/opt/homebrew/bin/node`) |
| Nest and ORMs | NestJS 12.6.3 on Express 5; Prisma 7.10.1 + `@prisma/adapter-pg`; TypeORM 1.1.3 + `@nestjs/typeorm` 12.0.3; node-pg 8.23.1 |
| Database | PostgreSQL 18.7 (embedded-postgres 18.7.0-beta.19) on the same machine, `fsync=off`, a fresh copy of the seeded database per server launch |
| Pools | 10 connections in every app and build (measured, [above](#method)) |
| Rust | rustc 1.98.1, release profile, `strip = true` |
| Load generator | oha 1.17.0 on the same machine: 50 connections, 2 s warm-up, 5 s measured, 3 repeats |
| Other load | nothing else was built or tested during the run; 1-minute load average 6.2 at the start, 4.8 to 8.0 when the load runs started (oha, PostgreSQL and the server share the machine), 8.3 at the end |

<img src="results/2026-12-17-374c06a-db-startup.svg" alt="Startup to the first good response: orm-prisma-relations node 247, engine 19, native 17; orm-typeorm-qb node 238, engine 19, native 16; orm-typeorm-write node 233, engine 18, native 14 ms" width="760">

<img src="results/2026-12-17-374c06a-db-idle-rss.svg" alt="Idle RSS: orm-prisma-relations node 133, engine 28, native 14; orm-typeorm-qb node 109, engine 23, native 5; orm-typeorm-write node 107, engine 23, native 5 MiB" width="760">

<img src="results/2026-12-17-374c06a-db-load-rss.svg" alt="Peak RSS under load: orm-prisma-relations node 290, engine 37, native 22; orm-typeorm-qb node 277, engine 32, native 15; orm-typeorm-write node 282, engine 35, native 18 MiB" width="760">

<img src="results/2026-12-17-374c06a-db-size.svg" alt="Artifact size (Node: dist + node_modules): orm-prisma-relations node 96.7, engine 12.4, native 9.6; orm-typeorm-qb node 36.6, engine 12.3, native 3.1; orm-typeorm-write node 36.6, engine 12.3, native 3.1 MiB" width="760">

<img src="results/2026-12-17-374c06a-db-throughput.svg" alt="Requests per second: orm-prisma-relations GET /workspaces/o1/members node 10,489, engine 12,983, native 13,250; orm-prisma-relations GET /boards/1 node 5,438, engine 8,377, native 8,313; orm-typeorm-qb GET /qb/articles/by-category/1 node 16,022, engine 13,681, native 13,905; orm-typeorm-qb GET /qb/blogs/paged node 8,208, engine 8,345, native 8,261; orm-typeorm-write GET /notes node 17,275, engine 19,651, native 19,356; orm-typeorm-write PUT /notes/1/vote node 5,830, engine 6,990, native 6,824; orm-typeorm-write POST /notes node 12,032, engine 14,873, native 14,271" width="760">

<img src="results/2026-12-17-374c06a-db-latency.svg" alt="p50 / p99 latency in ms: orm-prisma-relations GET /workspaces/o1/members node 3.3/10.3, engine 3.7/6.8, native 3.7/6.7; orm-prisma-relations GET /boards/1 node 6.7/18.7, engine 5.8/10.4, native 5.8/10.4; orm-typeorm-qb GET /qb/articles/by-category/1 node 2.1/6.3, engine 3.3/6.2, native 3.2/6.1; orm-typeorm-qb GET /qb/blogs/paged node 3.9/10.9, engine 6.1/8.2, native 6.2/8.6; orm-typeorm-write GET /notes node 2.1/6.2, engine 2.4/4.9, native 2.4/5.1; orm-typeorm-write PUT /notes/1/vote node 6.0/18.5, engine 7.1/10.8, native 7.3/11.0; orm-typeorm-write POST /notes node 3.0/9.0, engine 3.3/4.7, native 3.4/4.8" width="760">

### Throughput and latency

| App | Route | Build | req/s | p50 ms | p99 ms | peak RSS MiB | RSS after MiB | server CPU cores |
| --- | --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| orm-prisma-relations | GET /workspaces/:id/members (findMany, include user) | node | 10,489 (10,242-13,864) | 3.285 (3.222-3.330) | 10.322 (9.005-10.633) | 290.2 (286.4-290.9) | 290.2 (286.4-290.9) | 1.14 |
| orm-prisma-relations | GET /workspaces/:id/members (findMany, include user) | native | 13,250 (13,086-13,375) | 3.658 (3.625-3.707) | 6.665 (6.595-6.809) | 21.9 (21.8-22.0) | 21.9 (21.8-22.0) | 2.57 |
| orm-prisma-relations | GET /workspaces/:id/members (findMany, include user) | engine | 12,983 (12,927-13,129) | 3.731 (3.699-3.766) | 6.818 (6.743-6.903) | 36.8 (36.7-37.1) | 36.8 (36.7-37.1) | 2.52 |
| orm-prisma-relations | GET /boards/:id (findUnique, nested project, organization, members, files) | node | 5,438 (5,315-5,596) | 6.696 (6.613-6.752) | 18.662 (18.212-19.210) | 289.6 (285.9-290.2) | 289.6 (285.8-289.9) | 1.14 |
| orm-prisma-relations | GET /boards/:id (findUnique, nested project, organization, members, files) | native | 8,313 (7,343-8,397) | 5.832 (5.781-6.432) | 10.442 (10.392-14.400) | 21.1 (21.1-21.3) | 21.1 (21.1-21.3) | 2.52 |
| orm-prisma-relations | GET /boards/:id (findUnique, nested project, organization, members, files) | engine | 8,377 (8,305-8,390) | 5.806 (5.781-5.851) | 10.411 (10.374-10.424) | 35.8 (35.5-35.8) | 35.8 (35.5-35.8) | 2.53 |
| orm-typeorm-qb | GET /qb/articles/by-category/:id (query builder inner join) | node | 16,022 (15,441-16,213) | 2.074 (2.070-2.209) | 6.346 (6.292-7.184) | 276.5 (276.0-277.1) | 276.5 (276.0-277.1) | 1.05 |
| orm-typeorm-qb | GET /qb/articles/by-category/:id (query builder inner join) | native | 13,905 (13,362-14,051) | 3.193 (3.145-3.429) | 6.051 (6.028-6.538) | 13.4 (13.4-13.5) | 13.4 (13.4-13.5) | 1.75 |
| orm-typeorm-qb | GET /qb/articles/by-category/:id (query builder inner join) | engine | 13,681 (12,159-13,839) | 3.328 (3.228-3.810) | 6.196 (6.175-8.997) | 30.7 (30.7-30.8) | 30.7 (30.7-30.8) | 1.74 |
| orm-typeorm-qb | GET /qb/blogs/paged (left join, getManyAndCount) | node | 8,208 (8,088-8,366) | 3.927 (3.759-4.080) | 10.897 (10.849-11.606) | 247.3 (247.1-252.6) | 247.1 (247.1-251.9) | 1.10 |
| orm-typeorm-qb | GET /qb/blogs/paged (left join, getManyAndCount) | native | 8,261 (7,545-8,262) | 6.236 (6.195-6.651) | 8.560 (8.292-9.376) | 14.6 (14.5-14.7) | 14.6 (14.5-14.7) | 2.09 |
| orm-typeorm-qb | GET /qb/blogs/paged (left join, getManyAndCount) | engine | 8,345 (8,317-8,434) | 6.133 (6.071-6.143) | 8.159 (7.817-8.529) | 31.8 (31.5-32.1) | 31.8 (31.5-32.1) | 2.10 |
| orm-typeorm-write | GET /notes (find, ordered list) | node | 17,275 (17,041-17,486) | 2.128 (2.119-2.129) | 6.230 (6.195-6.272) | 275.6 (270.0-275.6) | 275.3 (269.4-275.6) | 1.05 |
| orm-typeorm-write | GET /notes (find, ordered list) | native | 19,356 (18,714-19,432) | 2.418 (2.412-2.501) | 5.076 (5.016-5.395) | 16.8 (16.8-17.2) | 16.8 (16.8-17.2) | 1.61 |
| orm-typeorm-write | GET /notes (find, ordered list) | engine | 19,651 (19,100-19,758) | 2.397 (2.371-2.427) | 4.911 (4.878-5.394) | 34.6 (34.5-34.6) | 34.6 (34.5-34.6) | 1.63 |
| orm-typeorm-write | PUT /notes/:id/vote (findOneBy + save: UPDATE) | node | 5,830 (5,411-5,865) | 6.021 (5.996-6.936) | 18.543 (18.522-21.420) | 240.9 (240.4-240.9) | 240.5 (240.1-240.6) | 1.10 |
| orm-typeorm-write | PUT /notes/:id/vote (findOneBy + save: UPDATE) | native | 6,824 (6,225-6,849) | 7.313 (7.280-7.704) | 10.957 (10.931-17.431) | 17.7 (16.5-18.6) | 17.7 (16.5-18.6) | 2.27 |
| orm-typeorm-write | PUT /notes/:id/vote (findOneBy + save: UPDATE) | engine | 6,990 (6,883-7,027) | 7.138 (7.103-7.204) | 10.821 (10.455-11.265) | 34.0 (33.8-34.5) | 34.0 (33.8-34.5) | 2.29 |
| orm-typeorm-write | POST /notes (save(create()): INSERT ... RETURNING) | node | 12,032 (10,438-12,201) | 2.952 (2.933-3.424) | 8.955 (8.847-21.851) | 281.5 (263.9-281.7) | 281.3 (263.9-281.5) | 1.03 |
| orm-typeorm-write | POST /notes (save(create()): INSERT ... RETURNING) | native | 14,271 (14,058-14,425) | 3.439 (3.424-3.482) | 4.840 (4.680-5.176) | 16.0 (16.0-16.4) | 16.0 (16.0-16.4) | 2.95 |
| orm-typeorm-write | POST /notes (save(create()): INSERT ... RETURNING) | engine | 14,873 (12,966-14,874) | 3.296 (3.289-3.695) | 4.714 (4.662-6.566) | 33.1 (32.0-33.2) | 33.1 (32.0-33.2) | 3.00 |

### Startup and idle memory

| App | Build | ready ms | idle RSS MiB |
| --- | --- | ---: | ---: |
| orm-prisma-relations | node | 247.0 (244.1-253.9) | 132.9 (132.6-133.3) |
| orm-prisma-relations | native | 17.1 (16.3-18.0) | 13.6 (13.6-13.7) |
| orm-prisma-relations | engine | 18.6 (18.1-19.9) | 28.4 (28.2-28.5) |
| orm-typeorm-qb | node | 237.9 (236.2-245.2) | 108.8 (108.3-108.9) |
| orm-typeorm-qb | native | 16.4 (15.6-19.8) | 5.0 (5.0-5.0) |
| orm-typeorm-qb | engine | 18.6 (18.3-19.2) | 23.1 (23.0-23.1) |
| orm-typeorm-write | node | 232.8 (228.7-244.7) | 107.2 (105.2-107.6) |
| orm-typeorm-write | native | 14.5 (14.0-14.6) | 4.8 (4.7-4.8) |
| orm-typeorm-write | engine | 17.5 (16.8-18.1) | 22.6 (22.6-22.7) |

### Build time and size

| App | tsc (Node) s | engine build s | native cold s | native rebuild s | engine binary MiB (program B) | native binary MiB | Node dist JS KiB | Node node_modules MiB (packages) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| orm-prisma-relations | 0.59 | 0.75 | 50.8 | 2.1 | 12.38 (120122) | 9.58 | 31.0 | 96.6 (124) |
| orm-typeorm-qb | 0.49 | 0.67 | 15.3 | 1.7 | 12.33 (61165) | 3.15 | 37.6 | 36.6 (139) |
| orm-typeorm-write | 0.47 | 0.64 | 14.8 | 1.4 | 12.30 (30941) | 3.07 | 18.2 | 36.6 (139) |

One-time: CLI + engine release build 66.6 s; the engine without a program is 12.34 MiB. Node needs a Node.js installation besides dist/ and node_modules (not counted).

## What the numbers show

Headlines, medians of this run; the engine build is what `nest-ultrafast build` puts out
by default:

- **Startup: about 13 times sooner.** The engine binary answers its first database-backed
  request 18 to 19 ms after `spawn`, the native one 14 to 17 ms, Nest on Node 233 to 247 ms.
  "Ready" includes connecting to PostgreSQL and the first query, which is why both binaries
  take about 8 to 10 ms longer than on the apps without a database (6 to 9 ms).
- **Memory: about 4.7 times less idle, 8 to 9 times less under load.** Idle RSS is 23 to
  28 MiB engine, 5 to 14 MiB native, 107 to 133 MiB Node; the peak under load is 32 to 37,
  15 to 22 and 277 to 290 MiB. The engine's idle RSS is larger than on the apps without a
  database (6.5 to 7.1 MiB in December's run at `1f3fc26`, before M14): its file is now
  12.3 MiB, Prisma's query compiler included, and more of it is touched at startup (not
  profiled). The Prisma app is the largest in all three builds.
- **Size: one 12.3 MiB file against 37 to 97 MiB plus Node.js.** The engine binary is 12.30
  to 12.38 MiB for every app (the engine with every supported package, plus a 31 to 120 KB
  program). The native binary is 3.07 to 3.15 MiB for the TypeORM apps and 9.58 MiB for the
  Prisma app, which links Prisma's query compiler. Node needs the app's `dist/` (18 to 38
  KiB of JavaScript), 36.6 MiB of `node_modules` (139 packages) for TypeORM or 96.6 MiB (124
  packages) for Prisma, and a Node.js installation.
- **Throughput is bounded by the database.** With PostgreSQL on the same machine and 10
  pooled connections, req/s depends mostly on the database: the engine serves 0.85 to 1.54
  times Node's requests, native 0.87 to 1.53. The binaries are ahead on 5 of 7 routes
  (1.12 to 1.26 times on four, 1.53 to 1.54 on Prisma's `GET /boards/1`, where Node runs
  the Prisma client's JavaScript for every request on 1.14 cores), level on
  `GET /qb/blogs/paged` (1.01 to 1.02) and behind on TypeORM's inner join
  (`GET /qb/articles/by-category/1`: 0.85 engine, 0.87 native). So the gains of the binaries show in startup, memory and size
  rather than in throughput.
- **Engine vs native: the same under load.** Within 4.2% of each other on every route, in
  both directions: the time per request goes to the database and the shared runtime, not
  to the app code that the engine interprets. The native binary starts 1.5 to 3 ms sooner
  and uses 15 to 18 MiB less memory.
- **Latency:** p99 is lower in both binaries on every route (4.7 to 10.4 ms against Node's
  6.2 to 18.7 ms); p50 is lower only on Prisma's `GET /boards/1` (5.8 against 6.7 ms) and
  0.3 to 2.3 ms higher on the other routes. Node has the longer tail: its p99 is 2.8 to
  3.1 times its p50, the binaries' 1.3 to 2.1 times.
- **Cores:** the binaries used 1.6 to 3.0 cores of the server's CPU, Node 1.0 to 1.1;
  PostgreSQL's own CPU is not counted in either.
- **Build:** an engine build takes 0.64 to 0.75 s and needs no Rust; a native build needs
  cargo: 15 s cold for a TypeORM app, 51 s for the Prisma app (its query compiler), 1.4 to
  2.1 s after a change. `tsc` takes 0.47 to 0.59 s.
- **Node varies the most:** its first repeat on Prisma's `GET /workspaces/o1/members` ran
  13,864 req/s, the other two 10,242 and 10,489; the binaries' runs spread by at most 13%
  of the median on any route.

## What the numbers do not show

- **One machine, database included.** Client, server and PostgreSQL share the 10 cores
  and the memory bus (1-minute load average 4.8 to 8.0 during the load runs). With the
  database on its own machine, round trips get longer and the server's share of the work
  changes; absolute numbers will not transfer, the ratios only roughly.
- **A fast, non-durable database.** `fsync=off`, the whole data set in memory, small seed
  tables: real databases take longer per query, which makes the server's own speed matter
  even less for throughput.
- **One pool size.** 10 connections against 50 client connections: requests queue for a
  connection. Other pool sizes or fewer client connections were not measured.
- **Saturation latency, not service time.** With 50 connections in a closed loop the server
  is always busy, so latency is mostly queueing. Nothing here is measured at a fixed, lower
  request rate.
- **Node with default settings.** No cluster mode, no `NODE_ENV=production`, no V8 flags, one
  process per build. Handler code in the binaries runs under the realm lock, one request at
  a time as on Node's event loop, so they too are one "event loop" per process.
- **Three apps, seven routes.** Reads with joins, an update and an insert through Prisma 7 and
  TypeORM; no Prisma write (the Prisma write app has another schema and the generated client
  is shared, one schema per run), no transactions spanning several requests, no large rows.
- **Short runs.** 5 s per run and 3 runs per route rank the builds when they differ by more
  than the spread, not differences of a few percent.
- **Build times** are of a warm machine with the cargo registry already downloaded, and
  include the TypeScript frontend; the one-time CLI and engine build is not counted per app.

## Earlier run: the http suite (2026-12-13)

One full run of the suite without a database (`--suite http`): four apps, the
`hello-world`, `params` and `pipeline` difftest apps and the nestjs/nest `01-cats-app`
sample, at revision `1f3fc26` on Node.js v24.21.0, while other agents were building and
testing on the machine. Its tables and findings, unchanged:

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

### What the 2026-12-13 numbers show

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

### What the 2026-12-13 numbers do not show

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
| `charts.mjs` | one SVG bar chart per metric from a results file (no dependencies) |
| `config.json` | suites, apps, routes and expected statuses, edits, pools, load settings, repeats, startups, port |
| `results/<date>-<revision>[-db].json` | every raw measurement, the environment and the medians |
| `results/<date>-<revision>[-db].md` | the tables of that run, as printed at the end |
| `results/<date>-<revision>-db-<metric>.svg` | the charts of that run (`charts.mjs`) |
