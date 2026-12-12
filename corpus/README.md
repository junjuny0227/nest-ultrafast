# Corpus

`apps.toml` lists the real-world apps that nest-ultrafast measures progress against. These are
the sample apps in the nestjs/nest repository, under `sample/`, pinned to commit
[`41d2d064e13c48999ef71f60cbefd6e549b88012`](https://github.com/nestjs/nest/tree/41d2d064e13c48999ef71f60cbefd6e549b88012/sample).
There are 39 apps, from `01-cats-app` to `39-file-storage`. The command that listed them
is in the header of `apps.toml`.

## Running it

```sh
npm run corpus                          # node corpus/run.mjs: all 39 apps
node corpus/run.mjs --app 01-cats-app   # one app (repeat --app for more); other results are kept
```

Prerequisites: `git`, `npm`, the Rust toolchain, and network access for the first run
(GitHub and the npm registry). The regular difftest (`npm run difftest`) does not use the
corpus and does not fetch nestjs/nest.

For each app, `corpus/run.mjs`:

1. **Fetches** nestjs/nest at the pinned commit into `corpus/.cache/nest` (gitignored):
   a shallow, blobless clone with a sparse checkout of `sample/`. This happens once; later
   runs reuse the checkout while it is at the pinned commit and unmodified. The sources
   are built unchanged.
2. **Installs** the app's dependencies: `npm ci` if the sample has a lockfile, otherwise
   `npm install`. If that fails, it tries once more with `--legacy-peer-deps` and records
   that it was needed. The installed `@nestjs/core` and `typescript` versions are recorded
   too, because a lockless `npm install` resolves them at run time. An install is cached
   (`node_modules/.nest-ultrafast-corpus-install.json`); delete `corpus/.cache` to start over.
3. **Builds** it with `nest-ultrafast build --app <dir>` (the debug CLI, built once at the
   start with `cargo build -p nest-ultrafast-cli`) and parses the `error[NUxxxx]` lines
   and their `--> file:line:column` locations.
4. **Compares** it with real Nest if the build succeeded and `corpus/cases/<app>.json`
   exists. This uses the same code as the difftest (`difftest/lib.mjs`): the oracle is
   compiled with the app's own `tsc -p tsconfig.build.json` and started as
   `node dist/main.js`. A cases file is either an array of cases as in `difftest/cases`, or
   `{ "port": 3000, "cases": [...] }` for an app that listens on a fixed port (most samples
   call `app.listen(3000)`). With a port, the oracle runs alone and answers every case,
   then the candidate does, on that port.

It then writes `corpus/results.json` and prints the counts per status, the diagnostic
codes by the number of apps that hit them, and a last line like:

```
corpus: 1/39 build, 1 match
```

`build` counts `builds`, `matches` and `mismatch`. The runner exits with 0 when it ran
to the end (whatever the statuses are) and 2 when it could not run (fetch failed, CLI
did not compile).

## Why `results.json` and not `apps.toml`

`apps.toml` is the hand-edited input: the pinned source and the app list. The runner
writes its output to a separate, generated `results.json` because:

- the runner needs no TOML writer (it has no dependencies) and never rewrites a file that
  people edit and comment;
- the output is structured (per-diagnostic locations, install details, case counts),
  which is plain JSON;
- the output is deterministic: no timestamps or machine paths, apps in `apps.toml` order,
  codes sorted. Two runs on the same commit give the same file, so a diff shows only
  real changes.

Each app entry has `name`, `status`, `install` (`command`, `versions`), `diagnostics`
(`count`, sorted unique `codes`, and `items` with code, file, line, column and the first
line of the message), `cases` (`total`, `matched`) after a difftest, and `error` (the last
lines of output) for `install_failed`, `build_error` and an aborted difftest. The top
records the nestjs/nest commit, the nest-ultrafast commit the CLI was built from
(`+dirty` if `crates/` or `frontend/` had uncommitted changes, `+changed-during-run` if
they changed while it ran) and the Node.js version, both of the last full run. An app
run alone with `--app` under another revision or Node.js version carries its own
`nestUltrafast` and `node` fields.

## Statuses

| Status           | Meaning                                                                                                        |
| ---------------- | -------------------------------------------------------------------------------------------------------------- |
| `install_failed` | `npm` could not install the dependencies, even with `--legacy-peer-deps`.                                      |
| `unsupported`    | `nest-ultrafast build` stops with located `NUxxxx` diagnostics. That is the correct failure mode for missing features. |
| `build_error`    | `nest-ultrafast build` fails any other way (frontend crash, generated Rust does not compile). This is a bug.  |
| `builds`         | `nest-ultrafast build` succeeds; there is no `corpus/cases/<app>.json`, so nothing was compared.               |
| `mismatch`       | Builds, but a difftest case differs from real Nest, or the difftest could not run to the end (see `error`).    |
| `matches`        | Builds, and every case in `corpus/cases/<app>.json` matches real Nest.                                         |
| `not_run`        | Only after `--app` on a fresh `results.json`: the other apps have not been run.                               |

A status is only ever set by a run, never by hand.

## Current state: 1/39 build, 1 match

Recorded in `results.json` (nest-ultrafast at M3b, Node.js 26.13, macOS arm64):

- **`01-cats-app` is `matches`: 20/20 cases** in `cases/01-cats-app.json` answer byte for
  byte like real Nest 12 (after the difftest's normalization). The sample is built
  unchanged: its global `ValidationPipe`, the two `APP_INTERCEPTOR`s (logging with
  `Date.now()`, and `TransformInterceptor`'s `map` into `{ data }`), `RolesGuard` with
  `@Roles` and `Reflector`, its own `ParseIntPipe` class, `Promise.resolve()` and the
  `console.log` after `app.listen()`. The cases cover the list wrapped as `{"data":[]}`,
  `findOne` through the app's pipe (and its `Validation failed` 400 for `abc`), the
  `RolesGuard` 403 on `POST /cats` with any body (the sample never sets `request.user`, so
  a create is always forbidden; the guard runs before `ValidationPipe`, so an invalid body
  is a 403 too), malformed JSON (the body parser answers 400 before the guard), and the
  list after the refused creates. Because the guard refuses every create, "create then
  list" can only show an empty list on this sample; `difftest/apps/pipeline` covers
  creates that pass the guard and the validation.
- **The other 38 apps are `unsupported`.** None installs or builds wrongly; every one stops
  with located diagnostics.
- **Install:** 30 apps need `npm install --legacy-peer-deps`, 7 install with plain
  `npm install`, and no sample has a lockfile. (For `01-cats-app`, the plain install
  fails because `@nestjs/schematics` wants TypeScript 6 and the sample pins 5.9.3.)
- **Codes, by the number of apps that hit them:** `NU0005` (module metadata: custom
  providers, dynamic modules) 20, `NU0004` (method bodies) 18, `NU0006` (bootstrap: other
  `app.*` calls, `NestFactory.create()` options, Swagger setup) 15, `NU0001`
  (decorators: Swagger, schedule and microservice decorators, Nest's serializer
  interceptors) 12, `NU0007` (class members) 11,
  `NU0003` (handler parameters) 4, `NU0000` (TypeScript errors) 3, `NU0008` (project
  setup) 3. Before M3b, `NU0006` hit 31 apps and `NU0001` 15.
- `31-graphql-federation-code-first` and `32-graphql-federation-schema-first` hold three
  apps each in subdirectories and have no `package.json` or `tsconfig.json` at the
  sample root, so the build reports `NU0008` there. The runner builds one app per sample.
- `NU0000` is TypeScript itself: `22-graphql-prisma` needs `prisma generate` (its client
  is not generated by the install), and `23-graphql-code-first` and
  `33-graphql-mercurius` do not type-check against the `@nestjs/graphql` that a lockless
  install resolves today.

Moving to a newer nestjs/nest commit means updating `[source] commit` and the app list
in `apps.toml`, deleting `corpus/.cache`, and rerunning.
