# Superseded measurements

Measurements that later ones replaced, kept with their method, machine and revision. The
current number of each fact lives with the fact: the engine size in
[architecture.md, Numbers](../architecture.md#numbers), the Nest core floor in
[architecture.md, Version policy](../architecture.md#version-policy), the benchmark on the
site's [benchmarks page](https://junjuny0227.github.io/nest-ultrafast/benchmarks.html) and in
[bench/README.md](../../bench/README.md). What changed in the design along the way is in
[milestones.md](milestones.md).

## Nest core floor before M16

The supported Nest core range starts at 12.5.0 since M16
([architecture.md, Version policy](../architecture.md#version-policy)).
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
