# JS-interop spike

A throwaway experiment, not a feature: can a JavaScript engine inside a nest-ultrafast
binary run real npm package code, and at what cost compared with just shipping Node? The
report, with the numbers and the recommendation, is
[docs/design/js-interop-spike.md](../../docs/design/js-interop-spike.md).

This directory is its own Cargo workspace (`[workspace]` in `Cargo.toml`): it is not a
member of the nest-ultrafast workspace, `cargo test --workspace` does not build it, and CI
does not run it.

## What is here

| Path | What |
| --- | --- |
| `js/entry.js` | The calls the host makes: zod, uuid, bcryptjs, jsonwebtoken, jose, helmet (as Express middleware), and the two routes of the load test. |
| `js/build.mjs` | Bundles `entry.js` and its packages into one classic script (`js/dist/bundle.js`) with esbuild: ESM and CommonJS resolved at build time, Node built-ins mapped to `js/shims/` and npm polyfills. |
| `js/prelude.js` | Evaluated before the bundle in every engine: host functions (random bytes, response headers), `setTimeout` as a microtask, a UTF-8 `TextEncoder`/`TextDecoder`. |
| `js/shims/` | The part of Node's `crypto` and `util/types` the packages reach. |
| `js/cases.json`, `js/node-run.mjs` | The differential check: the same calls on Node (unbundled, real built-ins), on Node running the bundle, and in each engine. |
| `src/` | The Rust host: one engine per cargo feature (`quickjs` = rquickjs 0.15, `boa` = boa_engine 0.22, `v8` = v8 158, `none` = the control without an engine), values converted both ways, a hyper server with helmet on every request, `POST /users` (zod + uuid) and `GET /token` (jsonwebtoken). |
| `nest-app/` | The Node baseline: the same routes and packages as a plain NestJS 12 app, run as `node dist/main.js` and as a Node single executable application (`sea/app`). |
| `scripts/measure.mjs` | Sizes, differential check, per-call cost, engine start, server start and memory, load (oha). |
| `scripts/scan.mjs` | Static scan of what the corpus's npm packages need from Node (needs the real-app cache that `node corpus/real/run.mjs` fills, outside the repository). |
| `scripts/tables.mjs` | `results/*.json` to `results/tables.md`. |
| `results/` | The measured run the report quotes. |

## Reproduce

macOS arm64 (the official Node download and `codesign` are for that platform), cargo,
Node 26 and npm, and [oha](https://github.com/hatoo/oha) 1.17.0
(`cargo install oha --version 1.17.0 --locked`):

```sh
spikes/js-interop/scripts/reproduce.sh            # about 20 minutes, most of it the load test
spikes/js-interop/scripts/reproduce.sh --quick    # fewer runs: checks that it all works
```

Engine switches for the `spike-<engine>` binaries: `SPIKE_WORKERS=n` (server threads, one
engine each; default one per core), `SPIKE_BOUNDARY=json` (values cross as JSON text),
`SPIKE_HOST_CRYPTO=1` (HMAC in Rust instead of in JavaScript).

The servers bind 127.0.0.1:3191. Everything the scripts write stays in this directory
(`target/`, `js/dist`, `nest-app/{dist,sea}`, `node_modules`, `results/`).
