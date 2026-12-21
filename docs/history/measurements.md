# Superseded measurements

Measurements that later ones replaced, kept with their method, machine and revision. The
current number of each fact lives with the fact: the engine size in
[architecture.md, Numbers](../architecture.md#numbers), the Nest core floor in
[architecture.md, Version policy](../architecture.md#version-policy), the benchmark on the
site's [benchmarks page](https://junjuny0227.github.io/nest-ultrafast/benchmarks.html) and in
[bench/README.md](../../bench/README.md). What changed in the design along the way is in
[milestones.md](milestones.md).

## Nest core floor 12.5.0 (M16)

From M16 (0.10.0) to M17 (0.12.0) the floors were `@nestjs/core`, `@nestjs/common` and
`@nestjs/platform-express` 12.5.0 and `@nestjs/swagger` 12.1.2; M18 lowered Nest core to
12.0.0 ([diagnostics.md, Releases before a fix](../diagnostics.md#releases-before-a-fix)).
The `floor` job at those releases, measured locally at `0c6aa64` (Node 26.15.0, Apple M5,
macOS 27.2.1; `node scripts/ci/drift.mjs --mode engine --pin @nestjs/core@12.5.0 --pin
@nestjs/common@12.5.0 --pin @nestjs/platform-express@12.5.0 --pin @nestjs/swagger@12.1.2`):
`bootstrap` refused for its `'Mixed/Case/'` (the only refusal), 4,327/4,327 cases in the
other 53 apps, wiring 16/16, observe 6/6, startup 68/68, logs 10/10, the runtime's port
tests green; the same with `--mode native` gave the same numbers, and the drift at the
latest releases stayed green in both modes (4,383/4,383 in 54 apps each, all six suites);
`shutdown.mjs` was left out with its app (no file of Nest's lifecycle hooks or
`nest-application*.js` changed between 12.5.0 and 12.6.2). The negative control in the
same tree: with the refusal turned off, `bootstrap` matched 54/56 at 12.5.0 and at 12.6.0
(the two `'Mixed/Case/'` cases failed), and 56/56 at 12.6.1 with it on.

## Nest core floor before M16

The supported Nest core range started at 12.5.0 from M16 (above).
Before M16 the floor was 12.6.2, one patch below the 12.6.3 the difftest apps install: every corpus
sample at its pinned nestjs/nest commit pins Nest 12.6.2 exactly, the corpus apps that
match compare real Nest 12.6.2 with the binary on every CI run, and the whole difftest
was rerun once against 12.6.2: 656 of 656 cases matched in engine and native mode
(2026-12-14, macOS arm64 Apple M5, Node 26.13.0; a scratch copy installed without the
lockfile, with npm `overrides` setting the three packages to 12.6.2; the only other
installed version that moved was strtok3, 10.8.0 to 10.9.0, which nothing reproduces).

## Engine and native at M6

`difftest/apps/hello-world` on an Apple M5, CLI built in debug, measured at M6 (when the
native build was the default and engine mode was `--engine`):

| | native (cargo, now `--native`) | engine (now the default) |
| --- | --- | --- |
| `build`, cold (new target directory) | 6.2 to 6.7 s (deps and runtime compiled per app) | 0.49 s |
| `build`, warm, app recompiled | 0.79 s | 0.49 s |
| `build`, warm, nothing changed | 0.57 s | 0.49 s |
| of which the frontend | 0.47 s | 0.47 s |
| `dist/app` size | 1,410,592 B | 2,780,848 B |
| engine (no app) | | 2,788,672 B |

The sizes were measured on 2026-12-14 (Apple M5, macOS arm64, at `50bf878`):
`cargo build --release -p nest-ultrafast-engine`, then `cargo run -q -p
nest-ultrafast-cli -- build --app difftest/apps/<app>` with and without `--engine`, and
`stat -f%z` of `dist/app`. Across the ten difftest apps a native `dist/app` is 1,410,592 B
(`hello-world`) to 1,677,536 B (`pipeline`), an engine one 2,776,288 B (`serve-static`)
to 2,826,448 B (`pipeline`).

An engine app is about 1.1 to 1.4 MB larger (1,370,256 B for `hello-world`, 1,148,912 B
for `pipeline`): it carries the whole runtime, every supported package and the JSON
reader, where the native build links only what the app's code reaches. The engine build is the
frontend plus about 20 ms to lower, copy, append and sign, the same for every app, and
needs no Rust toolchain.

The [benchmark](../benchmarks.md) (M7, release CLI, four apps) measured both builds against
Nest on Node: build time, size, startup, memory, throughput and latency; that first run,
without a database, is in
[bench/README.md](../../bench/README.md#earlier-run-the-http-suite-2026-12-13).

## The native backend on LIR: before and after

Moving the native backend onto LIR made its output slightly smaller and faster to
compile (same machine; the app crate rebuilt alone against the same runtime build, two
rounds each, identical results; `dist/app` after a full `build`):

| | before (IR printer) | after (LIR printer) |
| --- | --- | --- |
| hello-world: `main.rs` | 189 lines, 12,088 B | 173 lines, 10,833 B |
| hello-world: app crate compile (release) | 0.33 s | 0.30 s |
| hello-world: `dist/app` | 1,427,120 B | 1,410,592 B |
| params: `main.rs` | 478 lines, 45,698 B | 443 lines, 40,890 B |
| params: app crate compile (release) | 0.97 s | 0.73 s |
| params: `dist/app` | 1,527,056 B | 1,510,512 B |
| `build`, warm, nothing changed (hello-world / params) | 0.51 s / 0.54 s | 0.51 s / 0.54 s |

The visible difference in the generated code is that routes no longer build their lists
with `[global.clone(), vec![...]].concat()` (every route did, even with no enhancers)
and each enhancer is made once; where exactly the 16 KB of binary went was not
measured. A cold `build` (new target directory) stays 6.5 to 7.5 s on this machine,
almost all of it compiling the runtime and its dependencies, which did not change.

## The 2026-12-13 benchmark without a database

The first [benchmark](../benchmarks.md) run measured four apps without I/O (`hello-world`,
`params`, `pipeline` and the nestjs/nest `01-cats-app`; now `node bench/run.mjs --suite
http`) at revision `1f3fc26`, before M14 put Prisma's query compiler into the engine, on
Node.js v24.21.0 (Apple M5, release CLI;
[tables](../../bench/results/2026-12-13-1f3fc26.md)). The current run, on PostgreSQL, is
[2026-12-17-374c06a-db](../../bench/results/2026-12-17-374c06a-db.md); architecture.md
quotes it in [The core is a runtime container](../architecture.md#the-core-is-a-runtime-container) and
[Engine mode](../architecture.md#engine-mode).

- **Startup.** The startup the benchmark measures as a whole (the container's resolution
  included) was 6 to 9 ms from spawn to the first response.
- **Against Nest on Node** (medians across the four apps; the site's
  [benchmarks page](https://junjuny0227.github.io/nest-ultrafast/benchmarks.html#history-the-2026-12-13-run-without-a-database)
  has the whole table): ready after spawn in 160 to 194 ms on Node, 6.0 to 6.9 ms native
  and 8.3 to 9.4 ms engine; idle RSS 99 to 107 MiB on Node, 3.0 to 3.3 MiB native and 6.5
  to 7.1 MiB engine; throughput 0.97 to 1.55 times Node's native and 0.84 to 1.47 times
  engine. The [JS-interop spike](../design/js-interop-spike.md) quotes this run as the
  status quo.
- **Native against engine.** Native binaries were 1.35 to 1.60 MiB against the engine's
  2.65 to 2.70, idled at 3.0 to 3.3 MiB against 6.5 to 7.1, were ready 1.6 to 3.0 ms
  sooner, and the engine served 0 to 14% fewer requests per second, the most on the route
  with the most application code per request. A native build took 7.7 to 9.3 s cold and
  0.9 to 1.6 s after a change, against 0.51 to 0.57 s for an engine build.

## The first npm packs (M8)

Measured on the first packs (M8, 2026-12-14, documented with the packaging in `909ded7`,
before the engine carried Prisma): the main package `nest-ultrafast` was 82.0 kB packed
(298.3 kB unpacked, 53.5 kB of it the README), plus `typescript` 6.0.3 (4.5 MB packed);
`@nest-ultrafast/darwin-arm64` was 2.3 MB packed and 5.6 MB unpacked,
`@nest-ultrafast/linux-arm64-musl` 2.3 MB and 5.7 MB. The packages themselves are described
in [architecture.md, The packages](../architecture.md#the-packages).
