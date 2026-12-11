# Corpus

`apps.toml` lists the real-world apps that nest-ultrafast measures progress against. These are
the sample apps in the nestjs/nest repository, under `sample/`, pinned to commit
[`41d2d064e13c48999ef71f60cbefd6e549b88012`](https://github.com/nestjs/nest/tree/41d2d064e13c48999ef71f60cbefd6e549b88012/sample).

The list was taken with:

```sh
gh api 'repos/nestjs/nest/contents/sample?ref=41d2d064e13c48999ef71f60cbefd6e549b88012' -q '.[].name'
```

There are 39 apps, from `01-cats-app` to `39-file-storage`.

## Current state: 1/39 run, 0 pass

**No corpus runner exists yet.** One app has been run by hand; the other 38 have
`status = "not_run"` and have not been built with `nest-ultrafast build` or compared
against Node.

### 01-cats-app: `unsupported` (M2)

Built unchanged from the pinned commit with `nest-ultrafast build --app sample/01-cats-app`
after `npm install --legacy-peer-deps` (the sample's own lockless `npm install` fails:
`@nestjs/schematics@12.0.16` wants TypeScript 6, the sample pins 5.9.3). The build stops
with 8 located diagnostics, listed in `apps.toml`. What they mean:

- Its DI is now in reach: `CatsModule` provides `CatsService`, the controller injects it
  by type, `CoreModule` is imported, and the frontend reads all of it (ES module
  imports with `.js` and `await bootstrap()` included). The stateful part
  (`private readonly cats: Cat[] = []`, `this.cats.push(cat)`) is in the M2 subset.
- What is missing is outside M2: a global `ValidationPipe` with class-validator DTOs,
  a guard with `@Roles` metadata (`Reflector`), two `APP_INTERCEPTOR` custom providers,
  the app's own `ParseIntPipe` class, `Promise.resolve()` and logging in `main.ts`.

So the app does not pass and no difftest was run for it. The M2 features it uses are
covered by `difftest/apps/di`, which is a cats CRUD in the same shape without those
features.

## Statuses

| Status       | Meaning                                                                                                 |
| ------------ | ------------------------------------------------------------------------------------------------------- |
| `not_run`    | Not attempted yet. 38 apps are here today.                                                              |
| `unsupported`| `nest-ultrafast build` fails with `NUxxxx` diagnostics. That is the correct failure mode for missing features. |
| `build_error`| `nest-ultrafast build` fails in any other way (frontend crash, generated Rust does not compile). This is a bug. |
| `mismatch`   | Builds, but some difftest case differs from the Node oracle.                                            |
| `pass`       | Builds, and every difftest case matches the Node oracle.                                                |

`not_run` and `unsupported` (01-cats-app) are in use. The statuses are what a runner
will record; until it exists, a status is set only from an actual run, never by guess. A future runner should also record, per app, the
diagnostic codes it hit, so that the most common codes show what to support next.

## Planned runner

The runner is not built yet. The plan:

1. Fetch nestjs/nest at the pinned commit and copy `sample/<name>` unchanged.
2. Install its dependencies, then run `nest-ultrafast build --app <dir>`.
3. If the build succeeds, run the app's difftest cases against `node dist/main.js`, the
   same way `difftest/run.mjs` does for `difftest/apps/*`.
4. Write the status back into `apps.toml`.

Moving to a newer nestjs/nest commit means regenerating the list and resetting every
status to `not_run`.
