# Corpus

`apps.toml` lists the real-world apps that nest-ultrafast measures progress against. These are
the sample apps in the nestjs/nest repository, under `sample/`, pinned to commit
[`41d2d064e13c48999ef71f60cbefd6e549b88012`](https://github.com/nestjs/nest/tree/41d2d064e13c48999ef71f60cbefd6e549b88012/sample).

The list was taken with:

```sh
gh api 'repos/nestjs/nest/contents/sample?ref=41d2d064e13c48999ef71f60cbefd6e549b88012' -q '.[].name'
```

There are 39 apps, from `01-cats-app` to `39-file-storage`.

## Current state: 0/39 run

**No corpus runner exists yet.** Every app has `status = "not_run"`. None of them has
been built with `nest-ultrafast build` or compared against Node. Most of them use features
M0 does not support (dependency injection, parameters, pipes, other platforms). Until a
runner exists, the expected result for those is a build failure with `NUxxxx`
diagnostics.

## Statuses

| Status       | Meaning                                                                                                 |
| ------------ | ------------------------------------------------------------------------------------------------------- |
| `not_run`    | Not attempted yet. All 39 apps are here today.                                                          |
| `unsupported`| `nest-ultrafast build` fails with `NUxxxx` diagnostics. That is the correct failure mode for missing features. |
| `build_error`| `nest-ultrafast build` fails in any other way (frontend crash, generated Rust does not compile). This is a bug. |
| `mismatch`   | Builds, but some difftest case differs from the Node oracle.                                            |
| `pass`       | Builds, and every difftest case matches the Node oracle.                                                |

Only `not_run` is in use. The other statuses are what a runner will record. Each
status is set by a run, never by hand. A future runner should also record, per app, the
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
