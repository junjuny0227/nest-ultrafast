---
title: Benchmarks
description: Real Nest on Node.js against the engine and the native build of the same apps on PostgreSQL (Prisma, TypeORM) - startup, memory, size, throughput, latency and build time, with the method and its limits.
---

# Benchmarks

The benchmark compares real Nest on Node.js with both builds of the same applications: `nest-ultrafast build` (engine mode, the default: the program attached to the prebuilt engine) and `nest-ultrafast build --native` (Rust printed from the program, compiled by cargo). The harness, the method, every table and the raw runs are in [bench/README.md](https://github.com/junjuny0227/nest-ultrafast/blob/main/bench/README.md); this page is the short version.

```bash
cargo install oha --version 1.17.0 --locked               # the load generator, once
npm ci
node bench/run.mjs                                        # the db suite, about 15 minutes; --quick checks the harness
node bench/charts.mjs bench/results/<date>-<rev>-db.json  # one SVG chart per metric
```

## What is measured

`bench/run.mjs` exports the committed revision with `git archive`, builds the CLI and the engine there in release mode, and builds three difftest apps three ways. Their answers, SQL statements and table contents are already compared with Nest on Node by the [differential test](./verification): `orm-prisma-relations` (Prisma 7.10.1: `findMany` with an included relation, `findUnique` with nested relations), `orm-typeorm-qb` (TypeORM 1.1.3: a query-builder inner join, a left join with `getManyAndCount`) and `orm-typeorm-write` (a list, `findOneBy` + `save` as an `UPDATE`, `save(create())` as an `INSERT ... RETURNING`).

PostgreSQL 18.7 (`embedded-postgres`) runs on the same machine with `fsync=off`; every server launch gets a fresh copy of the app's seeded database. Each app uses a pool of 10 connections, and `pg_stat_activity` showed all three builds holding 10 under load. The one edit: the Prisma app's `max: 1` (kept by difftest for a stable statement log) becomes `max: 10` in all three builds. Before measuring, every route must answer each build with the same status, `content-type` and body as Node.

- **Startup and idle memory**: spawn to the first good response on a database-reading route, 10 launches per build after one discarded; RSS 500 ms later.
- **Size**: the binary; for Node, `dist/` plus the `node_modules` the app needs at run time (Node.js itself not counted).
- **Load**: [oha](https://github.com/hatoo/oha) 1.17.0, 50 connections, keep-alive, 2 s warm-up and 5 s measured, 3 repeats per route and build on a fresh server and database, the order of the builds rotated: throughput, p50 and p99 latency, peak RSS and the CPU cores the server used.
- **Build time**: `tsc`, the engine build, a cold and a warm native build.

## Results

One run at revision `374c06a` ([tables](https://github.com/junjuny0227/nest-ultrafast/blob/main/bench/results/2026-12-17-374c06a-db.md), [raw JSON](https://github.com/junjuny0227/nest-ultrafast/blob/main/bench/results/2026-12-17-374c06a-db.json)) on an Apple M5 (10 cores, 32 GiB, macOS 27.2.1) with Node.js v26.13.0, with nothing else built or tested meanwhile. Medians; ranges are across the three apps, throughput as a ratio to Node on the same route:

|  | Node.js (real Nest) | engine (`nest-ultrafast build`, default) | native (`--native`) |
| --- | ---: | ---: | ---: |
| Ready after spawn (incl. the first DB read) | 233 to 247 ms | 18 to 19 ms | 14 to 17 ms |
| Idle RSS | 107 to 133 MiB | 23 to 28 MiB | 5 to 14 MiB |
| Peak RSS under load | 277 to 290 MiB | 32 to 37 MiB | 15 to 22 MiB |
| Output size | 36.6 to 96.7 MiB (`dist/` + `node_modules`), plus Node.js | 12.30 to 12.38 MiB | 3.07 to 9.58 MiB |
| Throughput, times Node's | 1 | 0.85 to 1.54 | 0.87 to 1.53 |
| Server CPU cores under load | 1.0 to 1.1 | 1.6 to 3.0 | 1.6 to 3.0 |
| Build | `tsc` 0.47 to 0.59 s | 0.64 to 0.75 s | 15 to 51 s cold, 1.4 to 2.1 s rebuild |

| Route | Node req/s | engine req/s | native req/s | p50 / p99 ms (Node, engine, native) |
| --- | ---: | ---: | ---: | ---: |
| `orm-prisma-relations` `GET /workspaces/o1/members` | 10,489 | 12,983 | 13,250 | 3.3 / 10.3, 3.7 / 6.8, 3.7 / 6.7 |
| `orm-prisma-relations` `GET /boards/1` | 5,438 | 8,377 | 8,313 | 6.7 / 18.7, 5.8 / 10.4, 5.8 / 10.4 |
| `orm-typeorm-qb` `GET /qb/articles/by-category/1` | 16,022 | 13,681 | 13,905 | 2.1 / 6.3, 3.3 / 6.2, 3.2 / 6.1 |
| `orm-typeorm-qb` `GET /qb/blogs/paged` | 8,208 | 8,345 | 8,261 | 3.9 / 10.9, 6.1 / 8.2, 6.2 / 8.6 |
| `orm-typeorm-write` `GET /notes` | 17,275 | 19,651 | 19,356 | 2.1 / 6.2, 2.4 / 4.9, 2.4 / 5.1 |
| `orm-typeorm-write` `PUT /notes/1/vote` | 5,830 | 6,990 | 6,824 | 6.0 / 18.5, 7.1 / 10.8, 7.3 / 11.0 |
| `orm-typeorm-write` `POST /notes` | 12,032 | 14,873 | 14,271 | 3.0 / 9.0, 3.3 / 4.7, 3.4 / 4.8 |

![Startup to the first good response: orm-prisma-relations node 247, engine 19, native 17; orm-typeorm-qb node 238, engine 19, native 16; orm-typeorm-write node 233, engine 18, native 14 ms](../../bench/results/2026-12-17-374c06a-db-startup.svg)

![Idle RSS: orm-prisma-relations node 133, engine 28, native 14; orm-typeorm-qb node 109, engine 23, native 5; orm-typeorm-write node 107, engine 23, native 5 MiB](../../bench/results/2026-12-17-374c06a-db-idle-rss.svg)

![Peak RSS under load: orm-prisma-relations node 290, engine 37, native 22; orm-typeorm-qb node 277, engine 32, native 15; orm-typeorm-write node 282, engine 35, native 18 MiB](../../bench/results/2026-12-17-374c06a-db-load-rss.svg)

![Artifact size (Node: dist + node_modules): orm-prisma-relations node 96.7, engine 12.4, native 9.6; orm-typeorm-qb node 36.6, engine 12.3, native 3.1; orm-typeorm-write node 36.6, engine 12.3, native 3.1 MiB](../../bench/results/2026-12-17-374c06a-db-size.svg)

![Requests per second: orm-prisma-relations GET /workspaces/o1/members node 10,489, engine 12,983, native 13,250; orm-prisma-relations GET /boards/1 node 5,438, engine 8,377, native 8,313; orm-typeorm-qb GET /qb/articles/by-category/1 node 16,022, engine 13,681, native 13,905; orm-typeorm-qb GET /qb/blogs/paged node 8,208, engine 8,345, native 8,261; orm-typeorm-write GET /notes node 17,275, engine 19,651, native 19,356; orm-typeorm-write PUT /notes/1/vote node 5,830, engine 6,990, native 6,824; orm-typeorm-write POST /notes node 12,032, engine 14,873, native 14,271](../../bench/results/2026-12-17-374c06a-db-throughput.svg)

![p50 / p99 latency in ms: orm-prisma-relations GET /workspaces/o1/members node 3.3/10.3, engine 3.7/6.8, native 3.7/6.7; orm-prisma-relations GET /boards/1 node 6.7/18.7, engine 5.8/10.4, native 5.8/10.4; orm-typeorm-qb GET /qb/articles/by-category/1 node 2.1/6.3, engine 3.3/6.2, native 3.2/6.1; orm-typeorm-qb GET /qb/blogs/paged node 3.9/10.9, engine 6.1/8.2, native 6.2/8.6; orm-typeorm-write GET /notes node 2.1/6.2, engine 2.4/4.9, native 2.4/5.1; orm-typeorm-write PUT /notes/1/vote node 6.0/18.5, engine 7.1/10.8, native 7.3/11.0; orm-typeorm-write POST /notes node 3.0/9.0, engine 3.3/4.7, native 3.4/4.8](../../bench/results/2026-12-17-374c06a-db-latency.svg)

- **The default build's output.** One 12.3 MiB file that answers its first database query 18 to 19 ms after `spawn` (Node: 233 to 247 ms), idles at 23 to 28 MiB (Node: 107 to 133 MiB) and peaks at 32 to 37 MiB under load (Node: 277 to 290 MiB). Node needs 37 to 97 MiB of `dist/` and `node_modules`, plus Node.js.
- **Throughput is bounded by the database.** PostgreSQL shares the 10 cores with the server and the load generator, and every build talks to it over 10 connections: req/s is 0.85 to 1.54 times Node's (engine), ahead on 5 of 7 routes, level on one and behind on TypeORM's inner join. The binaries' gains show in startup, memory and size rather than in throughput.
- **0.17.2 and 0.17.1 against 0.17.0.** The results above are of an earlier revision. Keeping Node's query order (0.17.1) cost throughput, and 0.17.2 gives most of it back. In one run of each version on the same machine, the default build's median req/s against 0.17.0 was, for 0.17.1 and 0.17.2: `POST /notes` -11.6% and +1.1%, `PUT /notes/1/vote` -14.9% and -0.9%, `GET /qb/blogs/paged` -14.8% and +1.1%, `GET /boards/1` -10.4% and -4.4%; the other three routes are within 1.6% of 0.17.0 in 0.17.2. Differences of 1 to 2% are noise here. A second run is left out: its 0.17.0 part was disturbed (Node's own throughput fell by up to 30%).
- **Engine vs native.** Within 4.2% of each other under load on every route; the native binary starts 1.5 to 3 ms sooner, uses 15 to 18 MiB less memory and is 3.1 MiB (TypeORM) or 9.6 MiB (Prisma, with its query compiler) instead of 12.3 MiB, at the cost of a cargo build (15 s cold for TypeORM, 51 s for Prisma).
- **Latency.** p99 is lower in both binaries on every route (4.7 to 10.4 ms against 6.2 to 18.7 ms); p50 is lower only on Prisma's `GET /boards/1` and 0.3 to 2.3 ms higher elsewhere.

## What it does not show

- **One machine, database included**, under a 1-minute load average of 4.8 to 8.0 while oha, PostgreSQL and the server ran: absolute numbers will not transfer to another machine, the ratios only roughly. A database on its own machine, with `fsync` on and larger tables, makes queries slower and the server's own speed matter even less.
- **One pool size** (10) against 50 client connections, saturation latency rather than service time, Node with default settings in one process, and runs of 5 s that do not resolve differences of a few percent.
- **Three apps, seven routes**, no Prisma write (one Prisma schema per run).

The full list, with the reasons, is in [bench/README.md](https://github.com/junjuny0227/nest-ultrafast/blob/main/bench/README.md#what-the-numbers-do-not-show).

## History: the 2026-12-13 run without a database

The first run measured four apps without I/O (`hello-world`, `params`, `pipeline` and the nestjs/nest `01-cats-app`; now `node bench/run.mjs --suite http`) at revision `1f3fc26`, before M14 put Prisma's query compiler into the engine, on Node.js v24.21.0 while other agents loaded the machine ([tables](https://github.com/junjuny0227/nest-ultrafast/blob/main/bench/results/2026-12-13-1f3fc26.md)). Medians across the four apps:

| | Node.js | native (`--native`) | engine (default) |
| --- | ---: | ---: | ---: |
| Ready after spawn | 160 to 194 ms | 6.0 to 6.9 ms | 8.3 to 9.4 ms |
| Idle RSS | 99 to 107 MiB | 3.0 to 3.3 MiB | 6.5 to 7.1 MiB |
| Peak RSS under load (not `pipeline`) | 133 to 158 MiB | 4.7 to 5.0 MiB | 8.3 to 8.6 MiB |
| Throughput, times Node's | 1 | 0.97 to 1.55 | 0.84 to 1.47 |
| Server CPU cores under load | 1.01 to 1.04 | 1.39 to 2.63 | 1.33 to 2.61 |
| Build | `tsc` 0.34 to 0.39 s | 7.7 to 9.3 s cold, 0.9 to 1.6 s rebuild | 0.51 to 0.57 s |
| Output | 8.6 to 37.5 KiB of JavaScript, plus Node.js and `node_modules` | 1.35 to 1.60 MiB | 2.65 to 2.70 MiB |

Without a database, both binaries served 1.17 to 1.55 times Node's requests where a request is mostly HTTP, routing, parameters and JSON, and no more than Node on `pipeline` (three guards, three interceptors per request). The details are in [bench/README.md](https://github.com/junjuny0227/nest-ultrafast/blob/main/bench/README.md#earlier-run-the-http-suite-2026-12-13).
