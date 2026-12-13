---
title: Benchmarks
description: Real Nest on Node.js against the native and the engine build of the same apps - startup, memory, throughput, latency and build time, with the method and its limits.
---

# Benchmarks

The benchmark compares real Nest on Node.js with both builds of the same applications: `nest-ultrafast build --native` (Rust printed from the program, compiled by cargo) and `nest-ultrafast build` (engine mode, the default: the program attached to the prebuilt engine). The harness, the method, every table and the raw runs are in [bench/README.md](https://github.com/junjuny0227/nest-ultrafast/blob/main/bench/README.md); this page is the short version.

```bash
cargo install oha --version 1.17.0 --locked               # the load generator, once
npm ci
node corpus/run.mjs --app 01-cats-app --mode engine       # once: fetches the corpus app
node bench/run.mjs                                        # about 12 minutes; --quick checks the harness in 2 to 3
```

## What is measured

`bench/run.mjs` exports the committed revision with `git archive`, builds the CLI and the engine there in release mode, and builds four applications three ways: the `hello-world`, `params` and `pipeline` difftest apps and the nestjs/nest `01-cats-app` sample (with two edits, to its port and its tsconfig `types`, applied to all three builds). Two routes per app, from a string reply to three guards, three interceptors and a `ValidationPipe` failure. Before measuring, every route must answer each build with the same status, `content-type` and body as Node.

- **Build time and size**: `tsc`, the engine build, a cold and a warm native build.
- **Startup and idle memory**: spawn to the first good response, 10 launches per build after one discarded; RSS 500 ms later.
- **Load**: [oha](https://github.com/hatoo/oha) 1.17.0, 50 connections, keep-alive, 2 s warm-up and 5 s measured, 3 repeats per route and build on a fresh server, the order of the builds rotated: throughput, p50 and p99 latency, peak RSS and the CPU cores the server used.

## Results

One run, at revision `1f3fc26` ([tables](https://github.com/junjuny0227/nest-ultrafast/blob/main/bench/results/2026-12-13-1f3fc26.md), [raw JSON](https://github.com/junjuny0227/nest-ultrafast/blob/main/bench/results/2026-12-13-1f3fc26.json)). Medians across the four apps; throughput as a ratio to Node on the same route:

| | Node.js | native (`--native`) | engine (default) |
| --- | ---: | ---: | ---: |
| Ready after spawn | 160 to 194 ms | 6.0 to 6.9 ms | 8.3 to 9.4 ms |
| Idle RSS | 99 to 107 MiB | 3.0 to 3.3 MiB | 6.5 to 7.1 MiB |
| Peak RSS under load (not `pipeline`) | 133 to 158 MiB | 4.7 to 5.0 MiB | 8.3 to 8.6 MiB |
| Throughput, times Node's | 1 | 0.97 to 1.55 | 0.84 to 1.47 |
| Server CPU cores under load | 1.01 to 1.04 | 1.39 to 2.63 | 1.33 to 2.61 |
| Build | `tsc` 0.34 to 0.39 s | 7.7 to 9.3 s cold, 0.9 to 1.6 s rebuild | 0.51 to 0.57 s |
| Output | 8.6 to 37.5 KiB of JavaScript, plus Node.js and `node_modules` | 1.35 to 1.60 MiB | 2.65 to 2.70 MiB |

| Route | Node req/s | native req/s | engine req/s |
| --- | ---: | ---: | ---: |
| `hello-world` `GET /` | 60,986 | 94,703 | 88,783 |
| `hello-world` `GET /info` | 55,329 | 70,122 | 70,362 |
| `params` `GET /users/42/posts/7` | 53,931 | 63,232 | 62,984 |
| `params` `POST /body` | 47,467 | 69,945 | 69,978 |
| `pipeline` `GET /items` (3 guards, 3 interceptors) | 42,731 | 41,589 | 35,791 |
| `pipeline` `POST /items` (`ValidationPipe` 400) | 27,877 | 28,611 | 27,065 |
| `01-cats-app` `GET /cats/1` | 40,831 | 45,894 | 42,972 |
| `01-cats-app` `POST /cats` (guard 403) | 45,047 | 62,837 | 58,582 |

- **Startup and memory.** Both binaries are ready 17 to 32 times sooner and use about 15 to 35 times less memory than Node. The engine starts 1.6 to 3.0 ms later than the native build and uses about 3.5 MiB more, most likely because it carries the whole runtime and every supported package and decodes its program at startup (not profiled).
- **Throughput.** Both binaries serve more than Node where a request is mostly HTTP, routing, parameters and JSON. On `pipeline`, where each request runs three guards, three interceptors and (for the `POST`) a DTO validation, they are no faster than Node.
- **Engine vs native.** 0 to 14% slower depending on the route: equal where the time goes to the shared runtime (`/info`, both `params` routes), 6 to 7% slower on `hello-world` `GET /` and the cats routes, 5% on the `pipeline` `POST` and 14% on `pipeline` `GET /items`. The engine interprets the program in its VM where the native build runs compiled code; the gap grows with the application code per request.
- **Cores.** The servers used at most 2.6 cores of 10. HTTP and body parsing and routing run in parallel, but a request's handler, pipes, guards and interceptors run under one lock, the [realm](./how-it-works#concurrency-promises-and-the-realm-lock), one request at a time as on Node's event loop.
- **Latency.** p99 is lower in both binaries on every route but `pipeline`'s `POST` (where all three are within 6%); p50 is not lower. `pipeline` grows in memory in all three builds by design of the app (its `TraceService` keeps every event).

## What it does not show

- **One machine, shared.** Apple M5 (4 performance and 6 efficiency cores), 32 GiB, macOS 27.2.1; Node.js v24.21.0, rustc 1.98.1; client and server on the same machine over loopback, while other agents were building and testing on it (1-minute load average 2.4 to 6.2). Node varied the most: its first repeat on `hello-world` and `params` was 13 to 51% faster than the other two. Absolute numbers will not transfer to another machine, the ratios only roughly.
- **Saturation, not service time.** With 50 connections in a closed loop, latency is mostly queueing.
- **Small apps without I/O**, Node with default settings in one process, and runs of 5 s that do not resolve differences of a few percent.

The full list, with the reasons, is in [bench/README.md](https://github.com/junjuny0227/nest-ultrafast/blob/main/bench/README.md#what-the-numbers-do-not-show).
